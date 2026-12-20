// Integration-test helpers run only under `cargo test`; clippy's test
// allowances do not cover helper functions outside `#[test]`.
#![allow(clippy::expect_used, clippy::panic)]
#![allow(clippy::too_many_lines)]

//! Runtime fixture-directory resolution for the harness.
//! See `docs/test-specs/phase-12/harness-fixture-path-resolution.md`.
//!
//! These tests spawn the harness binary and mutate process-global environment
//! variables; run them under `--test-threads=1`.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use flex_odbc_test_harness::function_baselines;
use flex_odbc_test_harness::parameter_baselines;
use flex_odbc_test_harness::query_baselines;
use flex_odbc_test_support::EnvGuard;

const HARNESS: &str = env!("CARGO_BIN_EXE_flex-odbc-test-harness");
const TEST_DATA_ENV: &str = "FLEX_ODBC_TEST_DATA";
const SIDECAR_COMMANDS_ENV: &str = "FLEX_ODBC_CONFORMANCE_SIDECARS";
const SAMPLE_DATA_ENV: &str = "FLEX_ODBC_SAMPLE_DATA";

/// The one query shape the in-process CSV server (the Rust starter sample)
/// implements.
const CUSTOMER_TYPES_SQL: &str = "select customer_id, name, country, created_at, \
credit_limit, active, rating from customers order by customer_id";

/// Bound on every spawned harness run, so a regression fails instead of
/// hanging the test binary.
const WAIT: Duration = Duration::from_secs(60);

fn manifest_data_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("test-data")
}

fn expected_target_dir() -> PathBuf {
    std::env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("..")
                .join("target")
        })
}

/// Write a minimal fixture directory the in-process CSV server and the query
/// tier can both read: one customer with a distinctive name, an empty orders
/// table, and one query case whose expected row matches that customer.
fn write_fixture_dir(dir: &Path, case_name: &str, customer_name: &str) {
    std::fs::create_dir_all(dir.join("expected")).expect("create fixture directories");
    std::fs::write(
        dir.join("customers.csv"),
        format!(
            "customer_id,name,country,created_at,credit_limit,active,rating\n\
             1,{customer_name},US,2023-01-15T10:30:00Z,5000.00,true,4.5\n"
        ),
    )
    .expect("write customers.csv");
    std::fs::write(
        dir.join("orders.csv"),
        "order_id,customer_id,revenue,order_ts,discount_rate,quantity,paid\n",
    )
    .expect("write orders.csv");
    let document = serde_json::json!({
        "schemaVersion": 1,
        "cases": [{
            "name": case_name,
            "sql": CUSTOMER_TYPES_SQL,
            "ordered": true,
            "columns": [
                "customer_id",
                "name",
                "country",
                "created_at",
                "credit_limit",
                "active",
                "rating"
            ],
            "rows": [[
                "1",
                customer_name,
                "US",
                "2023-01-15 10:30:00.000",
                "5000.00",
                "1",
                "4.5"
            ]]
        }]
    });
    std::fs::write(
        dir.join("expected").join("query-baselines.json"),
        serde_json::to_string_pretty(&document).expect("serialize query baselines"),
    )
    .expect("write query-baselines.json");
}

/// Copy the built harness binary into `destination_dir` and return its path.
fn copy_harness(destination_dir: &Path) -> PathBuf {
    std::fs::create_dir_all(destination_dir).expect("create the destination directory");
    let source = Path::new(HARNESS);
    let file_name = source
        .file_name()
        .expect("the harness binary has a file name");
    let destination = destination_dir.join(file_name);
    std::fs::copy(source, &destination).expect("copy the harness binary");
    destination
}

/// Kills and reaps a spawned child if a test panics before it exits.
struct ChildGuard(Option<Child>);

impl Drop for ChildGuard {
    fn drop(&mut self) {
        if let Some(child) = self.0.as_mut() {
            drop(child.kill());
            drop(child.wait());
        }
    }
}

/// Run the harness binary with a bounded wait, removing the fixture and
/// sidecar environment variables so the run is deterministic.
fn run_harness(binary: &Path, args: &[&str], envs: &[(&str, &Path)]) -> (bool, String) {
    let mut command = Command::new(binary);
    command
        .args(args)
        .env_remove(TEST_DATA_ENV)
        .env_remove(SIDECAR_COMMANDS_ENV)
        .env_remove(SAMPLE_DATA_ENV)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (name, value) in envs {
        command.env(name, value);
    }
    let child = command
        .spawn()
        .unwrap_or_else(|error| panic!("spawn {}: {error}", binary.display()));
    let mut guard = ChildGuard(Some(child));
    let deadline = Instant::now() + WAIT;
    loop {
        let child = guard.0.as_mut().expect("the child is present");
        match child.try_wait().expect("poll the harness child") {
            Some(_) => break,
            None if Instant::now() >= deadline => {
                drop(child.kill());
                drop(child.wait());
                panic!("{} did not finish within {WAIT:?}", binary.display());
            }
            None => std::thread::sleep(Duration::from_millis(20)),
        }
    }
    let child = guard.0.take().expect("the child is present");
    let output = child
        .wait_with_output()
        .expect("collect the harness output");
    (
        output.status.success(),
        format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        ),
    )
}

fn assert_query_summary(success: bool, output: &str, context: &str) {
    assert!(success, "{context}:\n{output}");
    assert!(
        output
            .lines()
            .any(|line| line == "SUMMARY tier=queries passed=1 failed=0"),
        "{context}: the query tier must report one passing case:\n{output}"
    );
}

/// `FLEX_ODBC_TEST_DATA` selects every fixture path unconditionally, even when
/// the path does not exist, and leaves `target_dir()` alone.
#[test]
fn flex_odbc_test_data_selects_all_fixture_paths() {
    let temp = tempfile::tempdir().expect("tempdir");
    let selected = temp.path().join("selected-fixtures");
    assert!(
        !selected.exists(),
        "the selected path must not exist to prove there is no existence check"
    );

    let guard = EnvGuard::new();
    let target_before = flex_odbc_test_harness::target_dir();
    guard.set(TEST_DATA_ENV, selected.as_os_str());

    assert_eq!(query_baselines::data_dir(), selected);
    assert_eq!(
        query_baselines::query_baselines_path(),
        selected.join("expected").join("query-baselines.json")
    );
    assert_eq!(
        function_baselines::baselines_path(),
        selected.join("expected").join("function-baselines.json")
    );
    assert_eq!(
        parameter_baselines::parameter_baselines_path(),
        selected.join("expected").join("parameter-baselines.json")
    );
    assert_eq!(
        flex_odbc_test_harness::target_dir(),
        target_before,
        "target_dir() is dev-only and unaffected by FLEX_ODBC_TEST_DATA"
    );
    assert_eq!(
        flex_odbc_test_harness::target_dir(),
        expected_target_dir(),
        "target_dir() keeps CARGO_TARGET_DIR or CARGO_MANIFEST_DIR/../target"
    );

    // An empty value is treated as unset and falls through to the manifest
    // directory (the test binary lives under target/debug/deps, with no
    // beside-exe test-data directory).
    guard.set(TEST_DATA_ENV, "");
    assert_eq!(
        query_baselines::data_dir(),
        manifest_data_dir(),
        "an empty FLEX_ODBC_TEST_DATA falls through to the manifest directory"
    );
}

/// A copied harness binary finds `test-data/` beside itself, and the
/// in-process CSV server reads the same directory through
/// `FLEX_ODBC_SAMPLE_DATA`.
#[test]
fn copied_harness_finds_test_data_beside_executable() {
    let temp = tempfile::tempdir().expect("tempdir");
    let binary = copy_harness(temp.path());
    write_fixture_dir(
        &temp.path().join("test-data"),
        "beside_exe_case",
        "BesideExe",
    );

    let (success, output) = run_harness(
        &binary,
        &["--library", "--queries", "--case", "beside_exe_case"],
        &[],
    );
    assert_query_summary(
        success,
        &output,
        "the copied harness must find test-data beside itself",
    );
}

/// A copied harness binary finds `test-data/` one level above itself.
#[test]
fn copied_harness_finds_test_data_one_level_above_executable() {
    let temp = tempfile::tempdir().expect("tempdir");
    let binary = copy_harness(&temp.path().join("bin"));
    write_fixture_dir(&temp.path().join("test-data"), "above_exe_case", "AboveExe");

    let (success, output) = run_harness(
        &binary,
        &["--library", "--queries", "--case", "above_exe_case"],
        &[],
    );
    assert_query_summary(
        success,
        &output,
        "the copied harness must find test-data one level above itself",
    );
}

/// `FLEX_ODBC_TEST_DATA` wins over a beside-exe `test-data/` directory: the
/// env directory's unique case runs, and its customer data is what the
/// in-process CSV server reads.
#[test]
fn flex_odbc_test_data_overrides_beside_exe_fixtures() {
    let temp = tempfile::tempdir().expect("tempdir");
    let binary = copy_harness(temp.path());
    write_fixture_dir(
        &temp.path().join("test-data"),
        "beside_exe_case",
        "BesideExe",
    );
    let env_dir = temp.path().join("env-data");
    write_fixture_dir(&env_dir, "env_override_case", "EnvOverride");

    let (success, output) = run_harness(
        &binary,
        &["--library", "--queries", "--case", "env_override_case"],
        &[(TEST_DATA_ENV, env_dir.as_path())],
    );
    assert_query_summary(
        success,
        &output,
        "FLEX_ODBC_TEST_DATA must override the beside-exe fixtures",
    );
}

/// With no environment override and no beside-exe `test-data/`, the harness
/// still resolves the repository manifest directory.
#[test]
fn in_repo_manifest_fallback_still_works() {
    let guard = EnvGuard::new();
    guard.remove(TEST_DATA_ENV);
    assert_eq!(
        query_baselines::data_dir(),
        manifest_data_dir(),
        "with no env override and no beside-exe test-data, the manifest directory is the fallback"
    );

    let (success, output) = run_harness(
        Path::new(HARNESS),
        &["--library", "--queries", "--case", "customer_types"],
        &[],
    );
    assert_query_summary(
        success,
        &output,
        "the built harness must still find the in-repo fixtures",
    );
}
