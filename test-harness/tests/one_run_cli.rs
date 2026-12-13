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

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// The unified usage line must offer `--case` and `--scenario`; the deprecated
/// tier aliases are accepted but hidden from `usage()`.
#[test]
fn help_hides_deprecated_aliases() {
    let output = run(&["--help"]);
    let stdout = text(&output.stdout);
    assert!(output.status.success(), "--help must exit 0: {stdout}");
    assert!(
        stdout.contains("[--case <name>]... [--scenario <name>]..."),
        "the unified usage line must offer --case and --scenario: {stdout}"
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

/// The required conformance job must use the parity script, not a tier alias,
/// and the script must compare the replay summaries of the unified and
/// `--replay` runs.
#[test]
fn required_conformance_job_uses_parity_not_alias() {
    let root = repo_root();

    let ci = std::fs::read_to_string(root.join(".github/workflows/ci.yml"))
        .expect("read .github/workflows/ci.yml");
    let block = conformance_job_block(&ci);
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

/// The text from the `conformance:` job header through the line before the
/// next top-level job header (a two-space-indented `name:` line).
fn conformance_job_block(ci: &str) -> String {
    let lines: Vec<&str> = ci.lines().collect();
    let start = lines
        .iter()
        .position(|line| line.trim_end() == "  conformance:")
        .expect("ci.yml has a top-level conformance job");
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
