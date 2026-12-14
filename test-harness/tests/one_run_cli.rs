//! Unified harness run, hidden deprecated aliases, `--scenario`, and the CI
//! parity guard. See `docs/test-specs/phase-0/harness-one-run.md`.
//!
//! These tests spawn the harness binary and read repo files; they are fast and
//! do not run the full replay. Run them under `--test-threads=1`.

use std::path::PathBuf;
use std::process::{Command, Output};

const HARNESS: &str = env!("CARGO_BIN_EXE_flex-odbc-test-harness");

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("test-harness has a parent directory")
        .to_path_buf()
}

fn run(arguments: &[&str]) -> Output {
    Command::new(HARNESS)
        .args(arguments)
        .output()
        .unwrap_or_else(|error| panic!("spawn {HARNESS} with {arguments:?}: {error}"))
}

/// Spawn the harness with no ambient configured-sidecar list, so a test that
/// proves the in-process server is not acceptance cannot be satisfied by
/// `FLEX_ODBC_CONFORMANCE_SIDECARS`.
fn run_without_sidecar_env(arguments: &[&str]) -> Output {
    Command::new(HARNESS)
        .args(arguments)
        .env_remove("FLEX_ODBC_CONFORMANCE_SIDECARS")
        .output()
        .unwrap_or_else(|error| panic!("spawn {HARNESS} with {arguments:?}: {error}"))
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// The unified usage line must offer `--strict-acceptance`, `--case`, and
/// `--scenario`; the deprecated tier aliases are accepted but hidden from
/// `usage()`.
#[test]
fn help_hides_deprecated_aliases() {
    let output = run(&["--help"]);
    let stdout = text(&output.stdout);
    assert!(output.status.success(), "--help must exit 0: {stdout}");
    // The first blank-line-separated block is the usage synopsis; the new
    // modifier belongs there, beside the existing selectors.
    let synopsis = stdout.split("\n\n").next().unwrap_or_default();
    assert!(
        synopsis.contains("--strict-acceptance"),
        "the usage synopsis must offer --strict-acceptance: {stdout}"
    );
    assert!(
        synopsis.contains("--case <name>") && synopsis.contains("--scenario <name>"),
        "the usage synopsis must offer --case and --scenario: {stdout}"
    );
    for alias in ["--replay", "--queries", "--parameters"] {
        assert!(
            !stdout.contains(alias),
            "{alias} must not appear anywhere in --help output: {stdout}"
        );
    }
}

/// An unmatched `--scenario` name is an error that names the bad scenario,
/// raised before any server starts (so the process returns promptly).
#[test]
fn unknown_scenario_is_an_error() {
    let output = run(&["--library", "--scenario", "no_such_scenario_xyz"]);
    let stderr = text(&output.stderr);
    assert!(
        !output.status.success(),
        "an unmatched --scenario must fail: {stderr}"
    );
    assert!(
        stderr.contains("unknown function scenario"),
        "the error must say unknown function scenario: {stderr}"
    );
    assert!(
        stderr.contains("no_such_scenario_xyz"),
        "the error must name the unmatched scenario: {stderr}"
    );
}

/// `--case` keeps its query-tier meaning: it is invalid on a replay-only run
/// and the message states it requires a query-bearing run.
#[test]
fn case_requires_query_bearing_run() {
    let output = run(&["--library", "--replay", "--case", "customer_types"]);
    let stderr = text(&output.stderr);
    assert!(
        !output.status.success(),
        "--case on a replay-only run must fail: {stderr}"
    );
    assert!(
        stderr.contains("--case"),
        "the error must name --case: {stderr}"
    );
    assert!(
        stderr.contains("requires"),
        "the error must state the requirement: {stderr}"
    );
    assert!(
        stderr.contains("query-bearing"),
        "the error must say query-bearing: {stderr}"
    );
}

/// `--scenario` selects function-baseline scenarios, so it is invalid when no
/// replay-bearing tier runs.
#[test]
fn scenario_requires_replay_bearing_run() {
    let output = run(&["--library", "--queries", "--scenario", "x"]);
    let stderr = text(&output.stderr);
    assert!(
        !output.status.success(),
        "--scenario on a query-only run must fail: {stderr}"
    );
    assert!(
        stderr.contains("--scenario"),
        "the error must name --scenario: {stderr}"
    );
    assert!(
        stderr.contains("replay-bearing"),
        "the error must say replay-bearing: {stderr}"
    );
}

/// A deprecated alias still selects exactly its tier, is hidden but accepted,
/// and the lifecycle runs first and prints its summary.
#[test]
fn deprecated_alias_still_runs() {
    let output = run(&["--library", "--queries", "--case", "customer_types"]);
    let stdout = text(&output.stdout);
    let stderr = text(&output.stderr);
    assert!(
        output.status.success(),
        "--queries --case customer_types must pass: stdout:\n{stdout}\nstderr:\n{stderr}"
    );
    assert!(
        stdout
            .lines()
            .any(|line| line == "SUMMARY tier=queries passed=1 failed=0"),
        "the query tier must print one stable summary line: {stdout}"
    );
    assert!(
        stdout
            .lines()
            .any(|line| line.starts_with("SUMMARY tier=lifecycle ") && line.ends_with(" failed=0")),
        "the lifecycle runs first and prints its summary: {stdout}"
    );
    assert!(
        !stdout.contains("SUMMARY tier=replay"),
        "the --queries alias must not run the replay tier: {stdout}"
    );
}

/// Assert that a `--strict-acceptance` combination is rejected for a
/// recognized reason: the flag is parsed (not an unknown argument), the message
/// names the flag and every conflicting option, and, when given, states the
/// requirement.
fn assert_strict_acceptance_rejected(
    arguments: &[&str],
    conflicting: &[&str],
    requirement: Option<&str>,
) {
    let output = run_without_sidecar_env(arguments);
    let stderr = text(&output.stderr);
    assert!(
        !output.status.success(),
        "--strict-acceptance with {arguments:?} must fail: {stderr}"
    );
    assert!(
        !stderr.contains("unknown argument '--strict-acceptance'"),
        "--strict-acceptance must be a recognized flag: {stderr}"
    );
    assert!(
        stderr.contains("--strict-acceptance"),
        "the error must name --strict-acceptance: {stderr}"
    );
    for option in conflicting {
        assert!(
            stderr.contains(option),
            "the error must name the conflicting {option}: {stderr}"
        );
    }
    if let Some(requirement) = requirement {
        assert!(
            stderr.contains(requirement),
            "the error must state the {requirement:?} requirement: {stderr}"
        );
    }
}

/// `--strict-acceptance` is valid only for the unified run: every deprecated
/// tier alias is a usage error naming the alias and the unified-run requirement.
#[test]
fn strict_acceptance_rejects_tier_aliases() {
    for alias in ["--replay", "--queries", "--parameters"] {
        assert_strict_acceptance_rejected(
            &["--library", "--strict-acceptance", alias],
            &[alias],
            Some("unified"),
        );
    }
}

/// A `--case` selection is bisection, not acceptance: strict acceptance rejects
/// it and states the unified-run requirement.
#[test]
fn strict_acceptance_rejects_case_selection() {
    assert_strict_acceptance_rejected(
        &[
            "--library",
            "--strict-acceptance",
            "--case",
            "customer_types",
        ],
        &["--case"],
        Some("unified"),
    );
}

/// A `--scenario` selection is bisection, not acceptance: strict acceptance
/// rejects it and states the unified-run requirement.
#[test]
fn strict_acceptance_rejects_scenario_selection() {
    assert_strict_acceptance_rejected(
        &["--library", "--strict-acceptance", "--scenario", "x"],
        &["--scenario"],
        Some("unified"),
    );
}

/// The mock and the Java sample are strict and advertise nothing, so
/// `--allow-unsupported` is never valid with strict acceptance.
#[test]
fn strict_acceptance_rejects_allow_unsupported() {
    assert_strict_acceptance_rejected(
        &["--library", "--strict-acceptance", "--allow-unsupported"],
        &["--allow-unsupported"],
        Some("unified"),
    );
}

/// The Driver Manager flow is its own opt-in run, not the acceptance run, so
/// strict acceptance cannot be combined with `--dm`.
#[test]
fn strict_acceptance_rejects_driver_manager() {
    assert_strict_acceptance_rejected(
        &["--dm", "--dsn", "flex-odbc Test", "--strict-acceptance"],
        &["--dm"],
        None,
    );
}

/// The in-process CSV server is not acceptance: strict acceptance requires an
/// explicit `--sidecar` and says so.
#[test]
fn strict_acceptance_requires_an_explicit_sidecar() {
    assert_strict_acceptance_rejected(
        &["--library", "--strict-acceptance"],
        &["--sidecar"],
        Some("explicit"),
    );
}

/// The required conformance job must use the parity script, not a tier alias,
/// and the script must compare the replay summaries of the unified and
/// `--replay` runs.
#[test]
fn required_conformance_job_uses_parity_not_alias() {
    let root = repo_root();

    let ci = std::fs::read_to_string(root.join(".github/workflows/ci.yml"))
        .expect("read .github/workflows/ci.yml");
    let block = job_block(&ci, "conformance");
    assert!(
        block.contains("harness-parity.ps1"),
        "the conformance job must run scripts/harness-parity.ps1:\n{block}"
    );
    for alias in ["--replay", "--queries", "--parameters"] {
        assert!(
            !block.contains(alias),
            "the conformance job must not invoke {alias} directly:\n{block}"
        );
    }

    let script_path = root.join("scripts/harness-parity.ps1");
    assert!(
        script_path.is_file(),
        "missing parity script: {}",
        script_path.display()
    );
    let script = std::fs::read_to_string(&script_path).expect("read scripts/harness-parity.ps1");
    assert!(
        script.contains("--replay"),
        "the parity script must run the legacy --replay alias"
    );
    assert!(
        script.contains("SUMMARY tier=replay"),
        "the parity script must parse the replay summary line"
    );
    assert!(
        script.contains("SUMMARY tier=lifecycle"),
        "the parity script must assert the unified run's lifecycle summary"
    );
}

/// The required Java job runs strict acceptance: it drops its `case:` pin and
/// passes the action's `strict-acceptance` input, and the scripts carry the new
/// switch/flag.
#[test]
fn required_java_job_uses_strict_acceptance() {
    let root = repo_root();

    let ci = std::fs::read_to_string(root.join(".github/workflows/ci.yml"))
        .expect("read .github/workflows/ci.yml");
    let block = job_block(&ci, "samples_java");
    assert!(
        block.contains("./.github/actions/sample-conformance"),
        "the Java job must use the sample-conformance action:\n{block}"
    );
    assert!(
        block.contains("strict-acceptance: 'true'"),
        "the Java job must pass strict-acceptance: 'true':\n{block}"
    );
    assert!(
        !block.contains("case:"),
        "the Java job must not pin a case list:\n{block}"
    );

    let action =
        std::fs::read_to_string(root.join(".github/actions/sample-conformance/action.yml"))
            .expect("read .github/actions/sample-conformance/action.yml");
    let strict_at = action
        .find("strict-acceptance:")
        .expect("the sample-conformance action must declare the strict-acceptance input");
    let strict_block = &action[strict_at..];
    let strict_block = &strict_block[..strict_block.find("\nruns:").unwrap_or(strict_block.len())];
    assert!(
        strict_block.contains("default: 'false'"),
        "the strict-acceptance input must default to 'false':\n{action}"
    );

    let script = std::fs::read_to_string(root.join("scripts/sample-conformance.ps1"))
        .expect("read scripts/sample-conformance.ps1");
    assert!(
        script.contains("StrictAcceptance"),
        "sample-conformance.ps1 must gain a -StrictAcceptance switch"
    );
    assert!(
        script.contains("--strict-acceptance"),
        "sample-conformance.ps1 must forward --strict-acceptance to the harness"
    );

    let parity = std::fs::read_to_string(root.join("scripts/harness-parity.ps1"))
        .expect("read scripts/harness-parity.ps1");
    assert!(
        parity.contains("--strict-acceptance"),
        "harness-parity.ps1 must add --strict-acceptance to its unified mock run"
    );

    let test_script =
        std::fs::read_to_string(root.join("scripts/test.ps1")).expect("read scripts/test.ps1");
    assert!(
        test_script.contains("--strict-acceptance"),
        "test.ps1 must use --strict-acceptance for the Java replay/lifecycle waves"
    );
}

/// The text from the named top-level job header through the line before the
/// next top-level job header (a two-space-indented `name:` line).
fn job_block(ci: &str, job: &str) -> String {
    let header = format!("  {job}:");
    let lines: Vec<&str> = ci.lines().collect();
    let start = lines
        .iter()
        .position(|line| line.trim_end() == header)
        .unwrap_or_else(|| panic!("ci.yml has a top-level {job} job"));
    let mut block = String::new();
    for line in &lines[start..] {
        if !block.is_empty() && is_top_level_job_header(line) {
            break;
        }
        block.push_str(line);
        block.push('\n');
    }
    block
}

fn is_top_level_job_header(line: &str) -> bool {
    let trimmed_start = line.trim_start_matches(' ');
    let indent = line.len() - trimmed_start.len();
    indent == 2 && line.trim_end().ends_with(':') && !trimmed_start.starts_with('#')
}
