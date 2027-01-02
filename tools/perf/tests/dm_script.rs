//! The `scripts/perf.ps1` usage matrix and its report-only mock run.

#![allow(clippy::expect_used, clippy::panic)]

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
    run_with_env(args, &[])
}

fn run_with_env(args: &[&str], env: &[(&str, Option<&str>)]) -> Output {
    let mut command = Command::new("pwsh");
    command
        .args(["-NoProfile", "-NonInteractive", "-File"])
        .arg(script())
        .args(args)
        .env("FLEX_ODBC_PERF_NO_WARMUP", "1");
    for (key, value) in env {
        match value {
            Some(value) => {
                command.env(key, value);
            }
            None => {
                command.env_remove(key);
            }
        }
    }
    command.output().expect("PowerShell runs")
}

/// Create a `cargo.cmd` that records each argument on its own line and exits
/// 0, so the script's cargo fallback can be observed without building.
fn stub_cargo(directory: &Path) -> (PathBuf, PathBuf) {
    let bin = directory.join("stub-bin");
    fs::create_dir_all(&bin).expect("the stub bin directory");
    let args_file = directory.join("cargo-args.txt");
    let body = format!(
        "@echo off\r\n:loop\r\nif \"%~1\"==\"\" goto done\r\n>>\"{}\" echo %~1\r\nshift\r\ngoto loop\r\n:done\r\nexit /b 0\r\n",
        args_file.display()
    );
    fs::write(bin.join("cargo.cmd"), body).expect("the stub cargo");
    (bin, args_file)
}

fn path_with_stub(stub_bin: &Path) -> String {
    let mut paths = vec![stub_bin.to_path_buf()];
    if let Some(existing) = std::env::var_os("PATH") {
        paths.extend(std::env::split_paths(&existing));
    }
    std::env::join_paths(paths)
        .expect("a valid PATH")
        .to_string_lossy()
        .into_owned()
}

fn recorded_args(args_file: &Path) -> Vec<String> {
    fs::read_to_string(args_file)
        .expect("the stub cargo recorded its arguments")
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect()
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
        (&["-SkipLob"], "-SkipLob"),
        (&["-Target", "local", "-SkipLob"], "-SkipLob"),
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
    // and -Warmup. `-SkipLob` is passed because this test does not assert the
    // LOB phases; `convert_phase_sample_counts` in `mock_acceptance.rs` is the
    // one test that keeps them.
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
        "-SkipLob",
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
    assert_eq!(phases.len(), 26, "26 non-LOB phases");
    let samples = |name: &str| {
        phases
            .iter()
            .find(|phase| phase["name"] == name)
            .unwrap_or_else(|| panic!("the report has {name}"))["samples"]
            .as_u64()
            .expect("a sample count")
    };
    assert_eq!(samples("mock.scan.getdata.page100"), 2);
    assert_eq!(samples("mock.scan.bindcol.page100"), 2);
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
        "-SkipLob",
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
    assert_eq!(report["comparison"]["calibrator"], "mock.calibrate.cpu");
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
        "-SkipLob",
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

#[test]
fn perf_script_dll_mode() {
    let directory = tempfile::tempdir().expect("a temporary directory");

    // A missing DLL is a runtime failure naming the resolved path, with no
    // report. Resolve the temporary directory so a short (8.3) TEMP path on CI
    // matches the long path `scripts/perf.ps1` prints; strip the `\\?\` prefix
    // like `script()`.
    let resolved = fs::canonicalize(directory.path()).expect("the temporary directory resolves");
    let text = resolved.to_string_lossy();
    let resolved = PathBuf::from(text.strip_prefix(r"\\?\").unwrap_or(&text));
    let missing = resolved.join("missing.dll");
    let out = directory.path().join("missing.json");
    let output = run(&[
        "-Target",
        "mock",
        "-Dll",
        &missing.display().to_string(),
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
        Some(1),
        "stderr {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stdout.is_empty(), "stdout is empty");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains(&missing.display().to_string()),
        "stderr {stderr:?} names the resolved path"
    );
    assert!(!out.exists(), "no report is written for a missing DLL");

    // An existing DLL without the test trust seam proves the script passed
    // `--dll` instead of `--library`.
    let kernel = Path::new(r"C:\Windows\System32\kernel32.dll");
    let out = directory.path().join("kernel.json");
    let output = run(&[
        "-Target",
        "mock",
        "-Dll",
        &kernel.display().to_string(),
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
        Some(1),
        "stderr {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stdout.is_empty(), "stdout is empty");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("test trust seam absent"),
        "stderr {stderr:?}"
    );
    assert!(!out.exists(), "no report is written for a non-seam DLL");

    // `-Dll` without `-Dm` is valid only with `-Target mock`.
    let output = run(&["-Target", "java/h2", "-Dll", "p"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty(), "stdout is empty");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("-Dll"), "stderr {stderr:?} names -Dll");
}

#[test]
fn perf_script_environments() {
    let probes: &[(&[&str], &str)] = &[
        (&["-Target", "mock", "-Environments", "0"], "-Environments"),
        (&["-Environments", "0"], "-Environments"),
        (&["-Target", "local", "-Environments", "2"], "-Environments"),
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

    // The parallel and calibration phases record one sample per iteration.
    let directory = tempfile::tempdir().expect("a temporary directory");
    let out = directory.path().join("mock.json");
    let output = run(&[
        "-Target",
        "mock",
        "-Iterations",
        "2",
        "-Warmup",
        "0",
        "-ScanRows",
        "200",
        "-Environments",
        "2",
        "-SkipLob",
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
    let report: Value =
        serde_json::from_str(&fs::read_to_string(&out).expect("the report is written"))
            .expect("the report parses");
    let phases = report["phases"].as_array().expect("a phase array");
    for name in ["mock.env.parallel", "mock.calibrate.cpu"] {
        let entry = phases
            .iter()
            .find(|phase| phase["name"] == name)
            .unwrap_or_else(|| panic!("the report has {name}"));
        assert_eq!(entry["samples"], 2, "{name}");
    }

    // The cargo fallback passes `--environments 2` through to the tool.
    let (stub_bin, args_file) = stub_cargo(directory.path());
    let path = path_with_stub(&stub_bin);
    let out = directory.path().join("stub.json");
    let output = run_with_env(
        &[
            "-Target",
            "mock",
            "-Iterations",
            "2",
            "-Warmup",
            "0",
            "-ScanRows",
            "200",
            "-Environments",
            "2",
            "-SkipLob",
            "-Out",
            &out.display().to_string(),
        ],
        &[
            ("PATH", Some(path.as_str())),
            ("CARGO_BIN_EXE_flex-odbc-perf", None),
        ],
    );
    assert_eq!(
        output.status.code(),
        Some(0),
        "stderr {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let args = recorded_args(&args_file);
    let position = args
        .iter()
        .position(|arg| arg == "--environments")
        .expect("--environments is passed");
    assert_eq!(args.get(position + 1).map(String::as_str), Some("2"));
}

#[test]
fn perf_script_cargo_locked() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let (stub_bin, args_file) = stub_cargo(directory.path());
    let path = path_with_stub(&stub_bin);
    let out = directory.path().join("mock.json");
    let output = run_with_env(
        &[
            "-Target",
            "mock",
            "-Iterations",
            "1",
            "-Warmup",
            "0",
            "-ScanRows",
            "200",
            "-SkipLob",
            "-Out",
            &out.display().to_string(),
        ],
        &[
            ("PATH", Some(path.as_str())),
            ("CARGO_BIN_EXE_flex-odbc-perf", None),
        ],
    );
    assert_eq!(
        output.status.code(),
        Some(0),
        "stderr {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let args = recorded_args(&args_file);
    assert_eq!(
        &args[..9],
        [
            "run",
            "--locked",
            "-q",
            "-p",
            "flex-odbc-perf",
            "--",
            "--target",
            "mock",
            "--library"
        ]
    );

    // The prebuilt binary branch is unchanged: with CARGO_BIN_EXE set, the
    // stub cargo is never invoked.
    fs::remove_file(&args_file).expect("the stub record is removed");
    let out = directory.path().join("prebuilt.json");
    let prebuilt = env!("CARGO_BIN_EXE_flex-odbc-perf");
    let output = run_with_env(
        &[
            "-Target",
            "mock",
            "-Iterations",
            "1",
            "-Warmup",
            "0",
            "-ScanRows",
            "200",
            "-SkipLob",
            "-Out",
            &out.display().to_string(),
        ],
        &[
            ("PATH", Some(path.as_str())),
            ("CARGO_BIN_EXE_flex-odbc-perf", Some(prebuilt)),
        ],
    );
    assert_eq!(
        output.status.code(),
        Some(0),
        "stderr {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        !args_file.exists(),
        "the prebuilt binary runs without cargo"
    );
    assert!(out.exists(), "the prebuilt run writes its report");
}

#[test]
fn perf_script_prebuilt_missing() {
    // A set CARGO_BIN_EXE_flex-odbc-perf that names a missing file is a
    // failure naming the path, not a silent cargo fallback, with no report.
    let directory = tempfile::tempdir().expect("a temporary directory");
    let (stub_bin, args_file) = stub_cargo(directory.path());
    let path = path_with_stub(&stub_bin);
    let missing = directory.path().join("missing-perf.exe");
    let out = directory.path().join("prebuilt-missing.json");
    let output = run_with_env(
        &[
            "-Target",
            "mock",
            "-Iterations",
            "1",
            "-Warmup",
            "0",
            "-ScanRows",
            "200",
            "-SkipLob",
            "-Out",
            &out.display().to_string(),
        ],
        &[
            ("PATH", Some(path.as_str())),
            (
                "CARGO_BIN_EXE_flex-odbc-perf",
                Some(&missing.display().to_string()),
            ),
        ],
    );
    assert_eq!(
        output.status.code(),
        Some(1),
        "stderr {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stdout.is_empty(), "stdout is empty");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains(&missing.display().to_string()),
        "stderr {stderr:?} names the missing path"
    );
    assert!(
        !out.exists(),
        "no report is written for a missing prebuilt path"
    );
    assert!(
        !args_file.exists(),
        "a missing prebuilt path does not fall back to cargo"
    );
}

#[test]
#[allow(clippy::too_many_lines)]
fn perf_script_profile() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let (stub_bin, args_file) = stub_cargo(directory.path());
    let path = path_with_stub(&stub_bin);

    // Invalid profiles are usage errors: exit 2, empty stdout, stderr names
    // -Profile and the value, no report, and the stub cargo never runs. The
    // match is case-sensitive, so `Release` is rejected.
    for (value, expected_value) in [
        ("bogus", Some("bogus")),
        ("", None),
        ("Release", Some("Release")),
    ] {
        let out = directory
            .path()
            .join(format!("invalid-{}.json", value.len()));
        let output = run_with_env(
            &["-Profile", value, "-Out", &out.display().to_string()],
            &[
                ("PATH", Some(path.as_str())),
                ("CARGO_BIN_EXE_flex-odbc-perf", None),
            ],
        );
        assert_eq!(
            output.status.code(),
            Some(2),
            "-Profile {value:?}: stderr {}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(
            output.stdout.is_empty(),
            "-Profile {value:?}: stdout is empty"
        );
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.contains("-Profile"),
            "-Profile {value:?}: stderr {stderr:?}"
        );
        if let Some(expected) = expected_value {
            assert!(
                stderr.contains(expected),
                "-Profile {value:?}: stderr {stderr:?} names {expected}"
            );
        }
        assert!(!out.exists(), "-Profile {value:?}: no report is written");
        assert!(
            !args_file.exists(),
            "-Profile {value:?}: the stub cargo is never invoked"
        );
    }

    // Stub-cargo argv for both targets: debug (default and explicit) is
    // unchanged, release inserts `--release` at index 2, and the tool
    // arguments after `--` are identical.
    for target_args in [
        vec!["-Target", "local"],
        vec!["-Target", "mock", "-ScanRows", "200"],
    ] {
        let mut recorded: Vec<Vec<String>> = Vec::new();
        for profile_args in [
            vec![],
            vec!["-Profile", "debug"],
            vec!["-Profile", "release"],
        ] {
            if args_file.exists() {
                fs::remove_file(&args_file).expect("the stub record is removed");
            }
            let out = directory
                .path()
                .join(format!("stub-{}.json", target_args[1]));
            let mut args: Vec<String> = target_args.iter().map(|arg| (*arg).to_owned()).collect();
            args.extend(profile_args.iter().map(|arg| (*arg).to_owned()));
            args.extend([
                "-Iterations".to_owned(),
                "1".to_owned(),
                "-Warmup".to_owned(),
                "0".to_owned(),
                "-Out".to_owned(),
                out.display().to_string(),
            ]);
            let refs: Vec<&str> = args.iter().map(String::as_str).collect();
            let output = run_with_env(
                &refs,
                &[
                    ("PATH", Some(path.as_str())),
                    ("CARGO_BIN_EXE_flex-odbc-perf", None),
                ],
            );
            assert_eq!(
                output.status.code(),
                Some(0),
                "args {args:?}: stderr {}",
                String::from_utf8_lossy(&output.stderr)
            );
            recorded.push(recorded_args(&args_file));
        }

        // No -Profile and -Profile debug record identical debug argv.
        assert_eq!(recorded[0], recorded[1], "target {target_args:?}");
        assert_eq!(
            &recorded[0][..6],
            ["run", "--locked", "-q", "-p", "flex-odbc-perf", "--"],
            "target {target_args:?}"
        );
        assert!(
            !recorded[0].iter().any(|arg| arg == "--release"),
            "target {target_args:?}: debug passes no --release"
        );

        // -Profile release inserts exactly one --release at index 2.
        let release = &recorded[2];
        assert_eq!(
            &release[..7],
            [
                "run",
                "--locked",
                "--release",
                "-q",
                "-p",
                "flex-odbc-perf",
                "--"
            ],
            "target {target_args:?}"
        );
        assert_eq!(release[2], "--release");
        assert_eq!(
            release.iter().filter(|arg| *arg == "--release").count(),
            1,
            "target {target_args:?}"
        );
        assert_eq!(
            &recorded[0][6..],
            &release[7..],
            "target {target_args:?}: tool arguments are identical"
        );
    }

    // -Profile release without -Out leaves the default -Out path unchanged.
    if args_file.exists() {
        fs::remove_file(&args_file).expect("the stub record is removed");
    }
    let output = run_with_env(
        &["-Profile", "release"],
        &[
            ("PATH", Some(path.as_str())),
            ("CARGO_BIN_EXE_flex-odbc-perf", None),
        ],
    );
    assert_eq!(
        output.status.code(),
        Some(0),
        "stderr {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let args = recorded_args(&args_file);
    let position = args
        .iter()
        .position(|arg| arg == "--out")
        .expect("--out is passed");
    let out_arg = PathBuf::from(&args[position + 1]);
    let repo_root = {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .canonicalize()
            .expect("the repository root exists");
        let text = path.to_string_lossy();
        PathBuf::from(text.strip_prefix(r"\\?\").unwrap_or(&text))
    };
    assert_eq!(
        out_arg,
        repo_root.join(".local").join("perf").join("local.json")
    );

    // The prebuilt binary branch never invokes cargo for either profile and
    // reports the binary's own cfg, not the requested profile.
    if args_file.exists() {
        fs::remove_file(&args_file).expect("the stub record is removed");
    }
    let out = directory.path().join("prebuilt-release.json");
    let prebuilt = env!("CARGO_BIN_EXE_flex-odbc-perf");
    let output = run_with_env(
        &[
            "-Target",
            "mock",
            "-Profile",
            "release",
            "-Iterations",
            "1",
            "-Warmup",
            "0",
            "-ScanRows",
            "200",
            "-SkipLob",
            "-Out",
            &out.display().to_string(),
        ],
        &[
            ("PATH", Some(path.as_str())),
            ("CARGO_BIN_EXE_flex-odbc-perf", Some(prebuilt)),
        ],
    );
    assert_eq!(
        output.status.code(),
        Some(0),
        "stderr {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        !args_file.exists(),
        "the prebuilt binary runs without cargo for -Profile release"
    );
    let report: Value =
        serde_json::from_str(&fs::read_to_string(&out).expect("the report is written"))
            .expect("the report parses");
    let expected_profile = if cfg!(debug_assertions) {
        "debug"
    } else {
        "release"
    };
    assert_eq!(report["cargo_profile"], expected_profile);
    assert_eq!(report["machine_tag"]["cargo_profile"], expected_profile);
}
