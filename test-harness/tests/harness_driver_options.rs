// Integration-test helpers run only under `cargo test`; clippy's test
// allowances do not cover helper functions outside `#[test]`.
#![allow(clippy::expect_used, clippy::panic)]
#![allow(clippy::too_many_lines)]

//! Harness driver options: baseline directory override, optional setup SQL, and
//! per-sidecar environment variables (Phase 0).
//!
//! See `docs/test-specs/phase-0/harness-driver-options.md`. These tests are
//! fast, never run the full replay, and run under `--test-threads=1` (they
//! mutate process environment and spawn the harness binary).

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use flex_odbc_test_harness::parameter_baselines::{parameter_baselines_path, parameter_cases_from};
use flex_odbc_test_harness::query_baselines::data_dir;
use flex_odbc_test_harness::setup_sql::{load_setup_sql, split_setup_sql};
use flex_odbc_test_harness::*;
use flex_odbc_test_support::{EnvGuard, GrpcCommandServer};

const HARNESS: &str = env!("CARGO_BIN_EXE_flex-odbc-test-harness");
const BASELINE_DIR_VAR: &str = "FLEX_ODBC_HARNESS_BASELINE_DIR";
const NO_SERVER: &str = "could not start";

fn mock_path() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_flex-odbc-mock-sidecar"))
}

fn sidecar_command(path: &Path) -> String {
    format!("\"{}\"", path.display())
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn expected_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("test-harness has a parent directory")
        .join("test-data")
        .join("expected")
}

fn write_file(path: &Path, contents: &str) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("create parent directory");
    }
    std::fs::write(path, contents)
        .unwrap_or_else(|error| panic!("write {}: {error}", path.display()));
}

fn read_report(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

/// Spawn the harness with ambient sidecar, harness, mock, and ODBC-root
/// controls removed, so each test controls its own environment.
fn clean_cli(arguments: &[&str]) -> Command {
    let mut command = Command::new(HARNESS);
    command.args(arguments);
    for name in [
        "FLEX_ODBC_CONFORMANCE_SIDECARS",
        "FLEX_ODBC_HARNESS_CONNECTION_STRING",
        "FLEX_ODBC_HARNESS_LIFECYCLE_CONNECTION_STRING",
        "FLEX_ODBC_HARNESS_REPLAY_CONNECTION_STRING",
        "FLEX_ODBC_HARNESS_QUERIES_CONNECTION_STRING",
        "FLEX_ODBC_HARNESS_PARAMETERS_CONNECTION_STRING",
        BASELINE_DIR_VAR,
        "MOCK_SIDECAR_MODE",
        "MOCK_SIDECAR_SQLSTATE",
        "MOCK_SIDECAR_MESSAGE",
        "MOCK_SIDECAR_UNIMPLEMENTED_FUNCTIONS",
        "MOCK_SIDECAR_REPORT",
        "MOCK_SIDECAR_PIDFILE",
        "MOCK_SIDECAR_RECORD_CONNECTION_STRING",
        "FLEX_ODBC_ODBCINI_ROOT",
    ] {
        command.env_remove(name);
    }
    command
}

fn run_clean_cli(arguments: &[&str]) -> Output {
    clean_cli(arguments)
        .output()
        .unwrap_or_else(|error| panic!("spawn {HARNESS} with {arguments:?}: {error}"))
}

fn assert_no_secret(text: &str, secrets: &[&str], context: &str) {
    for secret in secrets {
        assert!(
            !text.contains(secret),
            "{context} must not contain credential {secret:?}: {text}"
        );
    }
}

/// A required term match: a flag term must not be a prefix of a longer flag
/// (so `--sidecar` is not satisfied by `--sidecar-env`).
fn mentions(text: &str, term: &str) -> bool {
    if !term.starts_with("--") {
        return text.contains(term);
    }
    text.match_indices(term).any(|(index, _)| {
        !text[index + term.len()..]
            .starts_with(|character: char| character.is_ascii_alphanumeric() || character == '-')
    })
}

fn assert_usage_error(arguments: &[&str], required: &[&str], forbidden: &[&str]) {
    let output = run_clean_cli(arguments);
    let stdout = text(&output.stdout);
    let stderr = text(&output.stderr);
    let combined = format!("{stdout}\n{stderr}");
    assert!(
        !output.status.success(),
        "arguments {arguments:?} must fail: {combined}"
    );
    for term in required {
        assert!(
            mentions(&stderr, term),
            "stderr for {arguments:?} must contain {term:?}: {stderr}"
        );
    }
    for term in forbidden {
        assert!(
            !combined.contains(term),
            "output for {arguments:?} must not contain {term:?}: {combined}"
        );
    }
}

/// Copy a checked-in baseline file into an override directory.
fn copy_checked_in(dir: &Path, name: &str) -> PathBuf {
    std::fs::create_dir_all(dir).expect("create override directory");
    let source = expected_dir().join(name);
    let target = dir.join(name);
    std::fs::copy(&source, &target)
        .unwrap_or_else(|error| panic!("copy {}: {error}", source.display()));
    target
}

/// A query baseline document whose one case runs the mock's modeled batch
/// select and expects the given first customer name.
fn custom_query_document(first_name: &str) -> String {
    serde_json::json!({
        "schemaVersion": 2,
        "cases": [{
            "name": "custom_two_customers",
            "sql": "select customer_id, name from customers where customer_id <= 2 order by customer_id",
            "ordered": true,
            "columns": [
                {
                    "name": "customer_id",
                    "typeCode": 4,
                    "columnSize": 10,
                    "decimalDigits": 0,
                    "nullable": false
                },
                {
                    "name": "name",
                    "typeCode": -9,
                    "columnSize": 64,
                    "decimalDigits": 0,
                    "nullable": false
                }
            ],
            "rows": [["1", first_name], ["2", "Bob"]]
        }]
    })
    .to_string()
}

#[test]
fn parse_sidecar_env_requires_key_value_form_without_echoing_values() {
    assert_eq!(
        parse_sidecar_env("KEY=VALUE"),
        Ok(("KEY".to_owned(), "VALUE".to_owned()))
    );
    assert_eq!(
        parse_sidecar_env("TOKEN=a=b"),
        Ok(("TOKEN".to_owned(), "a=b".to_owned()))
    );
    assert_eq!(
        parse_sidecar_env("EMPTY="),
        Ok(("EMPTY".to_owned(), String::new()))
    );

    const SECRET: &str = "SECRETVAL9x";
    let missing = parse_sidecar_env(SECRET).expect_err("a pair without '=' must be rejected");
    assert!(
        missing.contains("--sidecar-env"),
        "the error must name --sidecar-env: {missing}"
    );
    assert!(
        missing.contains("KEY=VALUE"),
        "the error must name the KEY=VALUE form: {missing}"
    );
    assert!(
        !missing.contains(SECRET),
        "the error must not echo the malformed argument: {missing}"
    );

    let empty_key = parse_sidecar_env("=SECRETVAL9x").expect_err("an empty key must be rejected");
    assert!(
        empty_key.contains("--sidecar-env"),
        "the error must name --sidecar-env: {empty_key}"
    );
    assert!(
        empty_key.contains("KEY=VALUE"),
        "the error must name the KEY=VALUE form: {empty_key}"
    );
    assert!(
        !empty_key.contains(SECRET),
        "the error must not echo the value: {empty_key}"
    );
}

#[test]
fn split_setup_sql_splits_on_top_level_semicolons() {
    let text = "create table t (id int); insert into t values ('a;b'); \
-- comment ; here\nselect \"a;b\", [c;d] /* ; */ from t;  ; /* only ; comment */ ; select 1";
    assert_eq!(
        split_setup_sql(text),
        vec![
            "create table t (id int)".to_owned(),
            "insert into t values ('a;b')".to_owned(),
            "-- comment ; here\nselect \"a;b\", [c;d] /* ; */ from t".to_owned(),
            "select 1".to_owned(),
        ]
    );

    // Doubled quotes escape within a literal or quoted identifier.
    assert_eq!(
        split_setup_sql("insert into t values ('it''s; ok'); select \"a\"\"b;c\" from t;"),
        vec![
            "insert into t values ('it''s; ok')".to_owned(),
            "select \"a\"\"b;c\" from t".to_owned(),
        ]
    );

    // A leading comment inside a statement is kept verbatim.
    assert_eq!(
        split_setup_sql("-- lead ; comment\nselect 1"),
        vec!["-- lead ; comment\nselect 1".to_owned()]
    );

    // A trailing statement without a semicolon is included.
    assert_eq!(split_setup_sql("select 1"), vec!["select 1".to_owned()]);
    assert_eq!(
        split_setup_sql("select 1;; select 2 ;"),
        vec!["select 1".to_owned(), "select 2".to_owned()]
    );

    // Empty, whitespace, and comment-only texts yield no statements.
    assert!(split_setup_sql("").is_empty());
    assert!(split_setup_sql("  \n\t ").is_empty());
    assert!(split_setup_sql(";;;").is_empty());
    assert!(split_setup_sql("-- only a comment ; here\n/* another ; one */").is_empty());

    // Unterminated constructs swallow the rest of the text into one statement.
    assert_eq!(
        split_setup_sql("select 1; select 'open; still here"),
        vec!["select 1".to_owned(), "select 'open; still here".to_owned(),]
    );
    assert_eq!(
        split_setup_sql("select \"open; still"),
        vec!["select \"open; still".to_owned()]
    );
    assert_eq!(
        split_setup_sql("select [open; still"),
        vec!["select [open; still".to_owned()]
    );
    assert_eq!(
        split_setup_sql("select 1; select 2 /* open; still here"),
        vec![
            "select 1".to_owned(),
            "select 2 /* open; still here".to_owned(),
        ]
    );

    let temp = tempfile::tempdir().expect("tempdir");
    let valid = temp.path().join("setup.sql");
    write_file(
        &valid,
        "create table t (id int);\n-- a comment\ninsert into t values ('a;b');\n",
    );
    assert_eq!(
        load_setup_sql(&valid).expect("load setup sql"),
        vec![
            "create table t (id int)".to_owned(),
            "-- a comment\ninsert into t values ('a;b')".to_owned(),
        ]
    );

    let empty = temp.path().join("empty.sql");
    write_file(&empty, "  \n\t\n");
    let error = load_setup_sql(&empty).expect_err("an empty setup file must be rejected");
    assert!(
        error.contains("--setup-sql"),
        "an empty setup error must name --setup-sql: {error}"
    );

    let comments = temp.path().join("comments.sql");
    write_file(&comments, "-- only a comment\n/* block ; comment */\n");
    let error = load_setup_sql(&comments).expect_err("a comment-only setup file must be rejected");
    assert!(
        error.contains("--setup-sql"),
        "a comment-only setup error must name --setup-sql: {error}"
    );

    let missing = temp.path().join("missing.sql");
    assert!(load_setup_sql(&missing).is_err());
}

#[test]
fn baseline_paths_resolve_override_or_checked_in_defaults() {
    assert_eq!(BASELINE_DIR_ENV, "FLEX_ODBC_HARNESS_BASELINE_DIR");

    let expected = data_dir().join("expected");
    let defaults = BaselinePaths::resolve(None);
    assert_eq!(defaults.query, expected.join("query-baselines.json"));
    assert_eq!(
        defaults.parameter,
        expected.join("parameter-baselines.json")
    );
    assert_eq!(defaults.function, expected.join("function-baselines.json"));

    let override_dir = Path::new("custom-baseline-dir");
    let overridden = BaselinePaths::resolve(Some(override_dir));
    assert_eq!(overridden.query, override_dir.join("query-baselines.json"));
    assert_eq!(
        overridden.parameter,
        override_dir.join("parameter-baselines.json")
    );
    assert_eq!(
        overridden.function,
        override_dir.join("function-baselines.json")
    );

    let env = EnvGuard::new();
    env.remove(BASELINE_DIR_VAR);
    assert_eq!(baseline_dir_from_env(), None);
    env.set(BASELINE_DIR_VAR, "");
    assert_eq!(
        baseline_dir_from_env(),
        None,
        "an empty environment value counts as unset"
    );
    env.set(BASELINE_DIR_VAR, "custom-env-dir");
    assert_eq!(
        baseline_dir_from_env(),
        Some(PathBuf::from("custom-env-dir"))
    );

    let temp = tempfile::tempdir().expect("tempdir");
    assert!(
        validate_baseline_dir(temp.path()).is_ok(),
        "an existing directory must be accepted"
    );

    let missing = temp.path().join("missing-baseline-dir");
    let missing_str = missing.display().to_string();
    let error = validate_baseline_dir(&missing).expect_err("a missing directory must be rejected");
    assert!(
        error.contains("--baseline-dir"),
        "the error must name --baseline-dir: {error}"
    );
    assert!(
        error.contains(&missing_str),
        "the error must name the offending path: {error}"
    );

    let file = temp.path().join("not-a-directory.txt");
    write_file(&file, "not a directory");
    let file_str = file.display().to_string();
    let error = validate_baseline_dir(&file).expect_err("a file must be rejected");
    assert!(
        error.contains("--baseline-dir"),
        "the error must name --baseline-dir: {error}"
    );
    assert!(
        error.contains(&file_str),
        "the error must name the offending path: {error}"
    );

    let cases = parameter_cases_from(&parameter_baselines_path())
        .expect("load the checked-in parameter cases from an explicit path");
    assert_eq!(cases.len(), 2);
    assert!(
        parameter_cases_from(&missing).is_err(),
        "a missing parameter baseline path must be rejected"
    );
}

#[test]
fn cli_baseline_dir_validation_precedes_server_start() {
    let temp = tempfile::tempdir().expect("tempdir");

    // Nonexistent directory.
    let missing = temp.path().join("missing-dir");
    let missing_str = missing.display().to_string();
    assert_usage_error(
        &[
            "--library",
            "--sidecar",
            "definitely-not-a-sidecar-9x",
            "--queries",
            "--case",
            "customer_types",
            "--baseline-dir",
            &missing_str,
        ],
        &["--baseline-dir", &missing_str],
        &[NO_SERVER],
    );

    // A file where a directory is required.
    let as_file = temp.path().join("baseline-file.txt");
    write_file(&as_file, "not a directory");
    let as_file_str = as_file.display().to_string();
    assert_usage_error(
        &[
            "--library",
            "--sidecar",
            "definitely-not-a-sidecar-9x",
            "--queries",
            "--case",
            "customer_types",
            "--baseline-dir",
            &as_file_str,
        ],
        &["--baseline-dir", &as_file_str],
        &[NO_SERVER],
    );

    // A directory missing the required query-baselines.json for --queries.
    let empty_dir = temp.path().join("empty-override");
    std::fs::create_dir_all(&empty_dir).expect("create empty override dir");
    let empty_dir_str = empty_dir.display().to_string();
    let missing_query = empty_dir.join("query-baselines.json");
    let missing_query_str = missing_query.display().to_string();
    assert_usage_error(
        &[
            "--library",
            "--sidecar",
            "definitely-not-a-sidecar-9x",
            "--queries",
            "--case",
            "customer_types",
            "--baseline-dir",
            &empty_dir_str,
        ],
        &["--baseline-dir", &missing_query_str],
        &[NO_SERVER],
    );

    // Malformed JSON names the offending file and does not start the sidecar.
    let bad_dir = temp.path().join("bad-json-override");
    let bad_file = bad_dir.join("query-baselines.json");
    write_file(&bad_file, "{ \"schemaVersion\": 2, \"cases\": [");
    let bad_dir_str = bad_dir.display().to_string();
    let bad_file_str = bad_file.display().to_string();
    assert_usage_error(
        &[
            "--library",
            "--sidecar",
            "definitely-not-a-sidecar-9x",
            "--queries",
            "--case",
            "customer_types",
            "--baseline-dir",
            &bad_dir_str,
        ],
        &["--baseline-dir", &bad_file_str],
        &[NO_SERVER],
    );

    // An invalid environment-only directory names --baseline-dir and the path.
    let output = clean_cli(&[
        "--library",
        "--sidecar",
        "definitely-not-a-sidecar-9x",
        "--queries",
        "--case",
        "customer_types",
    ])
    .env(BASELINE_DIR_VAR, &missing_str)
    .output()
    .expect("run the harness CLI");
    let stdout = text(&output.stdout);
    let stderr = text(&output.stderr);
    let combined = format!("{stdout}\n{stderr}");
    assert!(
        !output.status.success(),
        "an invalid baseline directory env var must fail: {combined}"
    );
    assert!(
        stderr.contains("--baseline-dir"),
        "the error must name --baseline-dir: {stderr}"
    );
    assert!(
        stderr.contains(&missing_str),
        "the error must name the offending path: {stderr}"
    );
    assert!(
        !combined.contains(NO_SERVER),
        "no server may start before baseline validation: {combined}"
    );

    // A partial override directory with only query-baselines.json works for
    // --queries, and sample CSVs still come from the resolved data_dir().
    let partial_dir = temp.path().join("partial-override");
    let partial_str = partial_dir.display().to_string();
    let copied = copy_checked_in(&partial_dir, "query-baselines.json");
    let copied_before = std::fs::read(&copied).expect("read the copied baseline");
    let output = run_clean_cli(&[
        "--library",
        "--queries",
        "--case",
        "customer_types",
        "--baseline-dir",
        &partial_str,
    ]);
    let stdout = text(&output.stdout);
    let stderr = text(&output.stderr);
    assert!(
        output.status.success(),
        "a partial override must run --queries: stdout:\n{stdout}\nstderr:\n{stderr}"
    );
    assert!(
        stdout
            .lines()
            .any(|line| line == "SUMMARY tier=queries passed=1 failed=0"),
        "{stdout}"
    );
    assert_eq!(
        std::fs::read(&copied).expect("read the override after the run"),
        copied_before,
        "the harness must not modify the override directory"
    );

    // The CLI flag wins over the environment variable.
    let output = clean_cli(&[
        "--library",
        "--queries",
        "--case",
        "customer_types",
        "--baseline-dir",
        &partial_str,
    ])
    .env(BASELINE_DIR_VAR, &missing_str)
    .output()
    .expect("run the harness CLI");
    let stdout = text(&output.stdout);
    let stderr = text(&output.stderr);
    assert!(
        output.status.success(),
        "the --baseline-dir flag must win over the env var: stdout:\n{stdout}\nstderr:\n{stderr}"
    );
}

#[test]
fn cli_baseline_dir_overrides_query_parameter_and_function_baselines() {
    let temp = tempfile::tempdir().expect("tempdir");
    let mock = mock_path();
    let bundled = sidecar_command(&mock);
    let expected = expected_dir();
    let query_checked_in =
        std::fs::read(expected.join("query-baselines.json")).expect("read query baselines");
    let parameter_checked_in =
        std::fs::read(expected.join("parameter-baselines.json")).expect("read parameter baselines");
    let function_checked_in =
        std::fs::read(expected.join("function-baselines.json")).expect("read function baselines");

    // Query tier: a custom case unknown to the checked-in fixture passes.
    let query_dir = temp.path().join("query-override");
    let query_dir_str = query_dir.display().to_string();
    let query_file = query_dir.join("query-baselines.json");
    let query_document = custom_query_document("Alice");
    write_file(&query_file, &query_document);
    let output = run_clean_cli(&[
        "--library",
        "--sidecar",
        &bundled,
        "--queries",
        "--case",
        "custom_two_customers",
        "--baseline-dir",
        &query_dir_str,
    ]);
    let stdout = text(&output.stdout);
    let stderr = text(&output.stderr);
    assert!(
        output.status.success(),
        "the custom query override must pass: stdout:\n{stdout}\nstderr:\n{stderr}"
    );
    assert!(
        stdout
            .lines()
            .any(|line| line == "SUMMARY tier=queries passed=1 failed=0"),
        "{stdout}"
    );
    assert_eq!(
        std::fs::read(&query_file).expect("read the override after the run"),
        query_document.as_bytes(),
        "the harness must not rewrite the override document"
    );

    // A modified expected row fails.
    write_file(&query_file, &custom_query_document("AlicX"));
    let output = run_clean_cli(&[
        "--library",
        "--sidecar",
        &bundled,
        "--queries",
        "--case",
        "custom_two_customers",
        "--baseline-dir",
        &query_dir_str,
    ]);
    let stdout = text(&output.stdout);
    let stderr = text(&output.stderr);
    assert!(
        !output.status.success(),
        "a modified expected row must fail: stdout:\n{stdout}\nstderr:\n{stderr}"
    );
    assert!(
        stdout
            .lines()
            .any(|line| line == "SUMMARY tier=queries passed=0 failed=1"),
        "{stdout}"
    );

    // A query case from the checked-in fixture is absent from this override,
    // so both selection and the error occur against the override before any
    // server starts.
    assert_usage_error(
        &[
            "--library",
            "--sidecar",
            "definitely-not-a-sidecar-9x",
            "--queries",
            "--case",
            "customer_types",
            "--baseline-dir",
            &query_dir_str,
        ],
        &["customer_types", "unknown query case"],
        &[NO_SERVER],
    );

    // Parameter tier: an unmodified copy passes; a modified expected row fails.
    let parameter_dir = temp.path().join("parameter-override");
    let parameter_file = copy_checked_in(&parameter_dir, "parameter-baselines.json");
    let output = run_clean_cli(&[
        "--library",
        "--sidecar",
        &bundled,
        "--parameters",
        "--baseline-dir",
        &parameter_dir.display().to_string(),
    ]);
    let stdout = text(&output.stdout);
    let stderr = text(&output.stderr);
    assert!(
        output.status.success(),
        "the copied parameter baseline must pass: stdout:\n{stdout}\nstderr:\n{stderr}"
    );
    assert!(
        stdout
            .lines()
            .any(|line| line == "SUMMARY tier=parameters passed=2 failed=0"),
        "{stdout}"
    );
    let parameter_text = std::fs::read_to_string(&parameter_file)
        .expect("read the copied parameter baseline")
        .replace("\"Carol\"", "\"CarolX\"");
    write_file(&parameter_file, &parameter_text);
    let output = run_clean_cli(&[
        "--library",
        "--sidecar",
        &bundled,
        "--parameters",
        "--baseline-dir",
        &parameter_dir.display().to_string(),
    ]);
    let stdout = text(&output.stdout);
    let stderr = text(&output.stderr);
    assert!(
        !output.status.success(),
        "a modified parameter expectation must fail: stdout:\n{stdout}\nstderr:\n{stderr}"
    );
    assert!(
        stdout
            .lines()
            .any(|line| line == "SUMMARY tier=parameters passed=1 failed=1"),
        "{stdout}"
    );

    // Function replay: a filtered override containing only connect_reconnect
    // replays green.
    let function_dir = temp.path().join("function-override");
    let function_dir_str = function_dir.display().to_string();
    let function_file = function_dir.join("function-baselines.json");
    let mut document: serde_json::Value =
        serde_json::from_slice(&function_checked_in).expect("parse function baselines");
    let scenarios = document["scenarios"]
        .as_array_mut()
        .expect("scenarios array");
    scenarios.retain(|scenario| scenario["name"].as_str() == Some("connect_reconnect"));
    assert_eq!(
        scenarios.len(),
        1,
        "the filtered override holds one scenario"
    );
    let filtered_text = serde_json::to_string(&document).expect("serialize function baselines");
    write_file(&function_file, &filtered_text);
    let output = run_clean_cli(&[
        "--library",
        "--sidecar",
        &bundled,
        "--replay",
        "--scenario",
        "connect_reconnect",
        "--baseline-dir",
        &function_dir_str,
    ]);
    let stdout = text(&output.stdout);
    let stderr = text(&output.stderr);
    assert!(
        output.status.success(),
        "the filtered function override must replay: stdout:\n{stdout}\nstderr:\n{stderr}"
    );
    assert!(
        stdout
            .lines()
            .any(|line| line == "SUMMARY tier=replay passed=1 failed=0 pending=0 skipped=0"),
        "{stdout}"
    );

    // A checked-in scenario absent from the override fails before any server
    // starts.
    assert_usage_error(
        &[
            "--library",
            "--sidecar",
            "definitely-not-a-sidecar-9x",
            "--replay",
            "--scenario",
            "connect_truncated_output",
            "--baseline-dir",
            &function_dir_str,
        ],
        &["connect_truncated_output", "unknown function scenario"],
        &[NO_SERVER],
    );

    // Modifying the override's expectation changes the replay outcome.
    let mut modified_document = document.clone();
    let steps = modified_document["scenarios"][0]["steps"]
        .as_array_mut()
        .expect("steps array");
    let step = steps
        .iter_mut()
        .find(|step| step["id"].as_str() == Some("connect_2"))
        .expect("connect_2 step");
    step["sqlState"] = serde_json::Value::String("99999".to_owned());
    write_file(
        &function_file,
        &serde_json::to_string(&modified_document).expect("serialize modified baselines"),
    );
    let output = run_clean_cli(&[
        "--library",
        "--sidecar",
        &bundled,
        "--replay",
        "--scenario",
        "connect_reconnect",
        "--baseline-dir",
        &function_dir_str,
    ]);
    let stdout = text(&output.stdout);
    let stderr = text(&output.stderr);
    assert!(
        !output.status.success(),
        "a modified function expectation must fail replay: stdout:\n{stdout}\nstderr:\n{stderr}"
    );
    assert!(
        stdout
            .lines()
            .any(|line| line == "SUMMARY tier=replay passed=0 failed=1 pending=0 skipped=0"),
        "{stdout}"
    );

    // Strict acceptance derives its counts from the full override directory.
    let strict_dir = temp.path().join("strict-override");
    write_file(
        &strict_dir.join("query-baselines.json"),
        &custom_query_document("Alice"),
    );
    copy_checked_in(&strict_dir, "parameter-baselines.json");
    write_file(&strict_dir.join("function-baselines.json"), &filtered_text);
    let output = run_clean_cli(&[
        "--library",
        "--sidecar",
        &bundled,
        "--strict-acceptance",
        "--baseline-dir",
        &strict_dir.display().to_string(),
    ]);
    let stdout = text(&output.stdout);
    let stderr = text(&output.stderr);
    assert!(
        output.status.success(),
        "strict acceptance over the override must pass: stdout:\n{stdout}\nstderr:\n{stderr}"
    );
    for line in [
        "SUMMARY tier=lifecycle passed=1 failed=0",
        "SUMMARY tier=replay passed=1 failed=0 pending=0 skipped=0",
        "SUMMARY tier=queries passed=1 failed=0",
        "SUMMARY tier=parameters passed=2 failed=0",
    ] {
        assert!(
            stdout.lines().any(|candidate| candidate == line),
            "missing {line}: {stdout}"
        );
    }
    assert!(
        !stdout.contains("strict acceptance:"),
        "no strict acceptance mismatch expected: {stdout}"
    );

    // The checked-in baseline files are never modified.
    assert_eq!(
        std::fs::read(expected.join("query-baselines.json")).expect("read query baselines"),
        query_checked_in,
        "the checked-in query baselines must not change"
    );
    assert_eq!(
        std::fs::read(expected.join("parameter-baselines.json")).expect("read parameter baselines"),
        parameter_checked_in,
        "the checked-in parameter baselines must not change"
    );
    assert_eq!(
        std::fs::read(expected.join("function-baselines.json")).expect("read function baselines"),
        function_checked_in,
        "the checked-in function baselines must not change"
    );
}

#[test]
fn cli_setup_sql_validation_precedes_server_start() {
    let temp = tempfile::tempdir().expect("tempdir");
    let setup_file = temp.path().join("setup.sql");
    write_file(
        &setup_file,
        "create table row_count_temp (id int not null, name varchar(20) null);\n",
    );
    let setup = setup_file.display().to_string();

    // --setup-sql requires a query- or parameter-bearing run.
    let output = run_clean_cli(&[
        "--library",
        "--sidecar",
        "definitely-not-a-sidecar-9x",
        "--replay",
        "--setup-sql",
        &setup,
    ]);
    let stdout = text(&output.stdout);
    let stderr = text(&output.stderr);
    let combined = format!("{stdout}\n{stderr}");
    assert!(
        !output.status.success(),
        "--setup-sql with --replay alone must fail: {combined}"
    );
    assert!(
        stderr.contains("--setup-sql"),
        "the error must name --setup-sql: {stderr}"
    );
    assert!(
        stderr.contains("query-bearing") || stderr.contains("parameter-bearing"),
        "the error must state the requirement: {stderr}"
    );
    assert!(
        !combined.contains(NO_SERVER),
        "no server may start before --setup-sql validation: {combined}"
    );

    // Rejected with --dm.
    assert_usage_error(
        &["--dm", "--dsn", "flex-odbc Test", "--setup-sql", &setup],
        &["--setup-sql", "--dm"],
        &[],
    );

    // Missing file names the flag and the path.
    let missing = temp.path().join("missing-setup.sql");
    let missing_str = missing.display().to_string();
    assert_usage_error(
        &[
            "--library",
            "--sidecar",
            "definitely-not-a-sidecar-9x",
            "--queries",
            "--case",
            "customer_types",
            "--setup-sql",
            &missing_str,
        ],
        &["--setup-sql", &missing_str],
        &[NO_SERVER],
    );

    // Empty and comment-only files are usage errors naming --setup-sql.
    let empty = temp.path().join("empty-setup.sql");
    write_file(&empty, "   \n\t\n");
    let empty_str = empty.display().to_string();
    assert_usage_error(
        &[
            "--library",
            "--sidecar",
            "definitely-not-a-sidecar-9x",
            "--queries",
            "--case",
            "customer_types",
            "--setup-sql",
            &empty_str,
        ],
        &["--setup-sql"],
        &[NO_SERVER],
    );

    let comments = temp.path().join("comments-setup.sql");
    write_file(&comments, "-- only a comment\n/* block ; comment */\n");
    let comments_str = comments.display().to_string();
    assert_usage_error(
        &[
            "--library",
            "--sidecar",
            "definitely-not-a-sidecar-9x",
            "--queries",
            "--case",
            "customer_types",
            "--setup-sql",
            &comments_str,
        ],
        &["--setup-sql"],
        &[NO_SERVER],
    );
}

#[test]
fn cli_setup_sql_executes_statements_before_query_tier() {
    let temp = tempfile::tempdir().expect("tempdir");
    let mock = mock_path();
    let bundled = sidecar_command(&mock);
    let setup_file = temp.path().join("setup.sql");
    write_file(
        &setup_file,
        "create table row_count_temp (id int not null, name varchar(20) null);\n\
         insert into row_count_temp (id, name) values (1, 'a');\n",
    );
    let setup = setup_file.display().to_string();

    let report = temp.path().join("setup-report.txt");
    let queries = "DSN=setupq;Server=sq;UID=su;PWD=setupqpw9x;";
    let output = clean_cli(&[
        "--library",
        "--sidecar",
        &bundled,
        "--queries",
        "--case",
        "customer_types",
        "--setup-sql",
        &setup,
        "--queries-connection-string",
        queries,
    ])
    .env("MOCK_SIDECAR_REPORT", &report)
    .output()
    .expect("run the harness CLI");
    let stdout = text(&output.stdout);
    let stderr = text(&output.stderr);
    assert!(
        output.status.success(),
        "setup plus query must pass: stdout:\n{stdout}\nstderr:\n{stderr}"
    );
    assert!(
        stdout
            .lines()
            .any(|line| line == "SUMMARY tier=setup passed=2 failed=0"),
        "{stdout}"
    );
    assert!(
        stdout
            .lines()
            .any(|line| line == "SUMMARY tier=queries passed=1 failed=0"),
        "{stdout}"
    );

    let report_text = read_report(&report);
    let lines: Vec<&str> = report_text.lines().collect();
    let query_line = lines
        .iter()
        .position(|line| {
            let lowered = line.to_ascii_lowercase();
            lowered.starts_with("exec_direct ") && lowered.contains("from customers")
        })
        .unwrap_or_else(|| panic!("the report has no query-tier execute line: {report_text:?}"));
    let setup_exec_lines = lines[..query_line]
        .iter()
        .filter(|line| **line == "request exec_direct")
        .count();
    assert!(
        setup_exec_lines >= 2,
        "the setup exec_direct requests must precede the query tier: {report_text:?}"
    );
    let setup_connects = lines
        .iter()
        .filter(|line| **line == "DSN=setupq;Server=sq;UID=su;PWD=***;")
        .count();
    assert!(
        setup_connects >= 2,
        "the setup and query tiers must use the configured queries connection string: {report_text:?}"
    );
    assert_no_secret(
        &format!("{stdout}\n{stderr}\n{report_text}"),
        &["setupqpw9x"],
        "the setup run",
    );

    // A parameter-only run also executes setup before the parameter tier.
    let parameter_output = clean_cli(&[
        "--library",
        "--sidecar",
        &bundled,
        "--parameters",
        "--setup-sql",
        &setup,
    ])
    .output()
    .expect("run the harness CLI");
    let parameter_stdout = text(&parameter_output.stdout);
    let parameter_stderr = text(&parameter_output.stderr);
    assert!(
        parameter_output.status.success(),
        "setup plus parameters must pass: stdout:\n{parameter_stdout}\nstderr:\n{parameter_stderr}"
    );
    assert!(
        parameter_stdout
            .lines()
            .any(|line| line == "SUMMARY tier=setup passed=2 failed=0"),
        "{parameter_stdout}"
    );
    assert!(
        parameter_stdout
            .lines()
            .any(|line| line == "SUMMARY tier=parameters passed=2 failed=0"),
        "{parameter_stdout}"
    );
}

#[test]
fn cli_setup_sql_failure_reports_diagnostics_and_exits_nonzero() {
    let temp = tempfile::tempdir().expect("tempdir");
    let mock = mock_path();
    let bundled = sidecar_command(&mock);
    let setup_file = temp.path().join("failing-setup.sql");
    write_file(
        &setup_file,
        "create table row_count_temp (id int not null, name varchar(20) null);\n\
         select * from missing_table /* FAIL */;\n",
    );
    let setup = setup_file.display().to_string();

    let output = run_clean_cli(&[
        "--library",
        "--sidecar",
        &bundled,
        "--queries",
        "--case",
        "customer_types",
        "--setup-sql",
        &setup,
    ]);
    let stdout = text(&output.stdout);
    let stderr = text(&output.stderr);
    let combined = format!("{stdout}\n{stderr}");
    assert!(
        !output.status.success(),
        "a failing setup statement must fail the run: {combined}"
    );
    assert!(
        combined.contains("setup statement 2"),
        "the failure must name the 1-based statement index: {combined}"
    );
    assert!(
        combined.contains("HY000"),
        "the failure must include the SQLSTATE: {combined}"
    );
    assert!(
        combined.contains("mock execute failure"),
        "the failure must include the diagnostic message: {combined}"
    );
    assert!(
        stdout
            .lines()
            .any(|line| line == "SUMMARY tier=setup passed=1 failed=1"),
        "{stdout}"
    );
    assert!(
        !stdout
            .lines()
            .any(|line| line.starts_with("SUMMARY tier=queries")),
        "the query tier must be skipped after a setup failure: {stdout}"
    );

    // A connect failure reports FAIL setup connect with the DBC diagnostics.
    let connect_output = run_clean_cli(&[
        "--library",
        "--sidecar",
        &bundled,
        "--queries",
        "--case",
        "customer_types",
        "--setup-sql",
        &setup,
        "--queries-connection-string",
        "",
    ]);
    let connect_stdout = text(&connect_output.stdout);
    let connect_stderr = text(&connect_output.stderr);
    let connect_combined = format!("{connect_stdout}\n{connect_stderr}");
    assert!(
        !connect_output.status.success(),
        "an empty queries connection string must fail setup connect: {connect_combined}"
    );
    assert!(
        connect_combined.contains("setup connect"),
        "the failure must name the setup connect: {connect_combined}"
    );
    assert!(
        connect_combined.contains("08001"),
        "the failure must include the DBC SQLSTATE: {connect_combined}"
    );
    assert!(
        connect_stdout
            .lines()
            .any(|line| line == "SUMMARY tier=setup passed=0 failed=1"),
        "{connect_stdout}"
    );
    assert!(
        !connect_stdout
            .lines()
            .any(|line| line.starts_with("SUMMARY tier=queries")),
        "the query tier must be skipped after a setup connect failure: {connect_stdout}"
    );
}

#[test]
fn cli_setup_sql_absent_is_a_noop() {
    let temp = tempfile::tempdir().expect("tempdir");
    let report = temp.path().join("no-setup-report.txt");
    let mock = mock_path();
    let bundled = sidecar_command(&mock);
    let output = clean_cli(&[
        "--library",
        "--sidecar",
        &bundled,
        "--queries",
        "--case",
        "customer_types",
    ])
    .env("MOCK_SIDECAR_REPORT", &report)
    .output()
    .expect("run the harness CLI");
    let stdout = text(&output.stdout);
    let stderr = text(&output.stderr);
    assert!(
        output.status.success(),
        "the run without --setup-sql must pass: stdout:\n{stdout}\nstderr:\n{stderr}"
    );
    assert!(
        stdout
            .lines()
            .any(|line| line == "SUMMARY tier=lifecycle passed=1 failed=0"),
        "{stdout}"
    );
    assert!(
        stdout
            .lines()
            .any(|line| line == "SUMMARY tier=queries passed=1 failed=0"),
        "{stdout}"
    );
    assert!(
        !stdout.lines().any(|line| line.contains("tier=setup")),
        "no setup line may print without --setup-sql: {stdout}"
    );
    assert!(
        !stderr.contains("tier=setup"),
        "no setup line may print on stderr without --setup-sql: {stderr}"
    );

    let report_text = read_report(&report);
    let exec_count = report_text
        .lines()
        .filter(|line| *line == "request exec_direct")
        .count();
    assert_eq!(
        exec_count, 1,
        "only the query tier may execute without --setup-sql: {report_text:?}"
    );
}

#[test]
fn cli_sidecar_env_validation_precedes_server_start() {
    const SECRET: &str = "SECRETVAL9x";

    assert_usage_error(
        &[
            "--library",
            "--sidecar",
            "definitely-not-a-sidecar-9x",
            "--queries",
            "--sidecar-env",
            SECRET,
        ],
        &["--sidecar-env", "KEY=VALUE"],
        &[SECRET, NO_SERVER],
    );

    let empty_key = format!("={SECRET}");
    assert_usage_error(
        &[
            "--library",
            "--sidecar",
            "definitely-not-a-sidecar-9x",
            "--queries",
            "--sidecar-env",
            &empty_key,
        ],
        &["--sidecar-env", "KEY=VALUE"],
        &[SECRET, NO_SERVER],
    );

    let pair = format!("KEY={SECRET}");
    assert_usage_error(
        &["--dm", "--dsn", "flex-odbc Test", "--sidecar-env", &pair],
        &["--sidecar-env", "--dm"],
        &[SECRET],
    );

    assert_usage_error(
        &[
            "--library",
            "--queries",
            "--case",
            "customer_types",
            "--sidecar-env",
            &pair,
        ],
        &["--sidecar-env", "--sidecar"],
        &[SECRET],
    );

    // Commands supplied only through FLEX_ODBC_CONFORMANCE_SIDECARS are not
    // an explicit --sidecar, so the pair is still rejected and no tier runs.
    let mock = mock_path();
    let configured = sidecar_command(&mock);
    let output = clean_cli(&[
        "--library",
        "--queries",
        "--case",
        "customer_types",
        "--sidecar-env",
        &pair,
    ])
    .env("FLEX_ODBC_CONFORMANCE_SIDECARS", &configured)
    .output()
    .expect("run the harness CLI");
    let stdout = text(&output.stdout);
    let stderr = text(&output.stderr);
    let combined = format!("{stdout}\n{stderr}");
    assert!(
        !output.status.success(),
        "--sidecar-env with env-provided commands must fail: {combined}"
    );
    assert!(
        mentions(&stderr, "--sidecar-env"),
        "the error must name --sidecar-env: {stderr}"
    );
    assert!(
        mentions(&stderr, "--sidecar"),
        "the error must name the explicit --sidecar flag: {stderr}"
    );
    assert!(
        !combined.contains(SECRET),
        "the error must not echo the value: {combined}"
    );
    assert!(!combined.contains("SUMMARY"), "no tier may run: {combined}");
}

#[test]
fn cli_sidecar_env_reaches_every_sidecar_process() {
    let temp = tempfile::tempdir().expect("tempdir");
    let mock = mock_path();
    let bundled = sidecar_command(&mock);

    // The pair reaches the mock child (the report file is written), and an
    // inherited variable still reaches it too.
    let report = temp.path().join("sidecar-env-report.txt");
    let record = temp.path().join("sidecar-env-record.txt");
    let pair = format!("MOCK_SIDECAR_REPORT={}", report.display());
    let output = clean_cli(&[
        "--library",
        "--sidecar",
        &bundled,
        "--queries",
        "--case",
        "customer_types",
        "--sidecar-env",
        &pair,
    ])
    .env("MOCK_SIDECAR_RECORD_CONNECTION_STRING", &record)
    .output()
    .expect("run the harness CLI");
    let stdout = text(&output.stdout);
    let stderr = text(&output.stderr);
    assert!(
        output.status.success(),
        "a valid --sidecar-env pair must pass: stdout:\n{stdout}\nstderr:\n{stderr}"
    );
    let report_text = read_report(&report);
    assert!(
        report_text.lines().any(|line| line == "DSN=queries;"),
        "the report file must be written by the child: {report_text:?}"
    );
    let record_text = read_report(&record);
    assert!(
        record_text.contains("DSN=queries;"),
        "the inherited environment must still reach the child: {record_text:?}"
    );

    // A later duplicate key wins with ASCII case-insensitive key matching.
    let report = temp.path().join("duplicate-report.txt");
    let bogus = temp.path().join("bogus-report.txt");
    let first = format!("mock_sidecar_report={}", bogus.display());
    let second = format!("MOCK_SIDECAR_REPORT={}", report.display());
    let output = clean_cli(&[
        "--library",
        "--sidecar",
        &bundled,
        "--queries",
        "--case",
        "customer_types",
        "--sidecar-env",
        &first,
        "--sidecar-env",
        &second,
    ])
    .output()
    .expect("run the harness CLI");
    let stdout = text(&output.stdout);
    let stderr = text(&output.stderr);
    assert!(
        output.status.success(),
        "duplicate --sidecar-env keys must succeed: stdout:\n{stdout}\nstderr:\n{stderr}"
    );
    assert!(
        report.exists(),
        "the later duplicate key must win: report missing at {}",
        report.display()
    );
    assert!(
        !bogus.exists(),
        "the earlier duplicate key must not be used: {} exists",
        bogus.display()
    );
    assert!(
        !read_report(&report).is_empty(),
        "the winning report path must receive output"
    );

    // Two --sidecar commands both receive the variables.
    let report = temp.path().join("two-sidecars-report.txt");
    let pair = format!("MOCK_SIDECAR_REPORT={}", report.display());
    let output = clean_cli(&[
        "--library",
        "--sidecar",
        &bundled,
        "--sidecar",
        &bundled,
        "--queries",
        "--case",
        "customer_types",
        "--sidecar-env",
        &pair,
    ])
    .output()
    .expect("run the harness CLI");
    let stdout = text(&output.stdout);
    let stderr = text(&output.stderr);
    assert!(
        output.status.success(),
        "two sidecars with --sidecar-env must pass: stdout:\n{stdout}\nstderr:\n{stderr}"
    );
    let report_text = read_report(&report);
    let lifecycle_lines = report_text
        .lines()
        .filter(|line| *line == "DSN=mock;UID=user;PWD=***;")
        .count();
    assert!(
        lifecycle_lines >= 4,
        "both sidecar processes must receive MOCK_SIDECAR_REPORT: {report_text:?}"
    );

    // The library helper overrides an inherited value only for the child and
    // leaves the parent environment unchanged.
    let env = EnvGuard::new();
    let inherited = temp.path().join("inherited-pidfile.txt");
    let overridden = temp.path().join("override-pidfile.txt");
    env.set("MOCK_SIDECAR_PIDFILE", &inherited);
    let server = GrpcCommandServer::start_with_env(
        &bundled,
        &[(
            "MOCK_SIDECAR_PIDFILE".to_owned(),
            overridden.display().to_string(),
        )],
    )
    .expect("start the mock command server with env");
    assert!(!server.endpoint().is_empty());
    assert!(
        !inherited.exists(),
        "the env pair must override the inherited value for the child"
    );
    let pid = std::fs::read_to_string(&overridden)
        .expect("the override environment must reach the child");
    assert!(
        !pid.trim().is_empty()
            && pid
                .trim()
                .chars()
                .all(|character| character.is_ascii_digit()),
        "the pidfile holds the child pid: {pid:?}"
    );
    assert_eq!(
        std::env::var("MOCK_SIDECAR_PIDFILE").ok(),
        Some(inherited.display().to_string()),
        "the parent environment must not be modified"
    );
    drop(server);
}

#[test]
fn cli_sidecar_env_values_never_echoed() {
    const SECRET: &str = "sk-credential-9x-secret";
    let pair = format!("API_KEY={SECRET}");

    assert_usage_error(
        &["--dm", "--dsn", "flex-odbc Test", "--sidecar-env", &pair],
        &["--sidecar-env", "--dm"],
        &[SECRET],
    );
    assert_usage_error(
        &[
            "--library",
            "--queries",
            "--case",
            "customer_types",
            "--sidecar-env",
            &pair,
        ],
        &["--sidecar-env", "--sidecar"],
        &[SECRET],
    );
    assert_usage_error(
        &[
            "--library",
            "--sidecar",
            "definitely-not-a-sidecar-9x",
            "--queries",
            "--sidecar-env",
            SECRET,
        ],
        &["--sidecar-env", "KEY=VALUE"],
        &[SECRET, NO_SERVER],
    );
    let empty_key = format!("={SECRET}");
    assert_usage_error(
        &[
            "--library",
            "--sidecar",
            "definitely-not-a-sidecar-9x",
            "--queries",
            "--sidecar-env",
            &empty_key,
        ],
        &["--sidecar-env", "KEY=VALUE"],
        &[SECRET, NO_SERVER],
    );

    // A failing run with a valid pair does not echo the value either.
    let mock = mock_path();
    let bundled = sidecar_command(&mock);
    let output = run_clean_cli(&[
        "--library",
        "--sidecar",
        &bundled,
        "--queries",
        "--case",
        "no_such_case_9x",
        "--sidecar-env",
        &pair,
    ]);
    let combined = format!("{}\n{}", text(&output.stdout), text(&output.stderr));
    assert!(
        !output.status.success(),
        "an unknown case must fail the run: {combined}"
    );
    assert!(
        !combined.contains(SECRET),
        "the sidecar-env value must never be echoed: {combined}"
    );
}

#[test]
fn cli_defaults_unchanged_with_no_new_flags() {
    // In-process CSV path.
    let output = run_clean_cli(&["--library", "--queries", "--case", "customer_types"]);
    let stdout = text(&output.stdout);
    let stderr = text(&output.stderr);
    assert!(
        output.status.success(),
        "the default in-process run must pass: stdout:\n{stdout}\nstderr:\n{stderr}"
    );
    assert!(
        stdout
            .lines()
            .any(|line| line == "SUMMARY tier=lifecycle passed=1 failed=0"),
        "{stdout}"
    );
    assert!(
        stdout
            .lines()
            .any(|line| line == "SUMMARY tier=queries passed=1 failed=0"),
        "{stdout}"
    );
    assert!(
        !stdout.lines().any(|line| line.contains("tier=setup")),
        "no setup line may print: {stdout}"
    );

    // Mock sidecar with the default strings and an empty baseline-dir env var.
    let temp = tempfile::tempdir().expect("tempdir");
    let report = temp.path().join("defaults-report.txt");
    let mock = mock_path();
    let bundled = sidecar_command(&mock);
    let output = clean_cli(&[
        "--library",
        "--sidecar",
        &bundled,
        "--queries",
        "--case",
        "customer_types",
    ])
    .env("MOCK_SIDECAR_REPORT", &report)
    .env(BASELINE_DIR_VAR, "")
    .output()
    .expect("run the harness CLI");
    let stdout = text(&output.stdout);
    let stderr = text(&output.stderr);
    assert!(
        output.status.success(),
        "the default mock run must pass: stdout:\n{stdout}\nstderr:\n{stderr}"
    );
    assert!(
        stdout
            .lines()
            .any(|line| line == "SUMMARY tier=lifecycle passed=1 failed=0"),
        "{stdout}"
    );
    assert!(
        stdout
            .lines()
            .any(|line| line == "SUMMARY tier=queries passed=1 failed=0"),
        "{stdout}"
    );
    assert!(
        !stdout.lines().any(|line| line.contains("tier=setup")),
        "no setup line may print: {stdout}"
    );
    let report_text = read_report(&report);
    assert!(
        report_text
            .lines()
            .filter(|line| *line == "DSN=mock;UID=user;PWD=***;")
            .count()
            >= 2,
        "the default lifecycle connection string changed: {report_text:?}"
    );
    assert!(
        report_text.lines().any(|line| line == "DSN=queries;"),
        "the default query connection string changed: {report_text:?}"
    );
}
