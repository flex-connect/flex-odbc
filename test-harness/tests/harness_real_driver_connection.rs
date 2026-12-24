// Integration-test helpers run only under `cargo test`; clippy's test
// allowances do not cover helper functions outside `#[test]`.
#![allow(clippy::expect_used, clippy::panic)]
#![allow(clippy::too_many_lines)]

//! Harness real-driver connections and per-user DSN (Phase 0).
//!
//! See `docs/test-specs/phase-0/harness-real-driver-connection.md`. These tests
//! are fast, never run the full replay, and run under `--test-threads=1`
//! (they mutate process environment and spawn the harness binary).

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use flex_odbc::setup_engine::dsn::ConnectionString;
use flex_odbc::setup_engine::registry::{ODBCINI_ROOT_ENV, OdbcIni, Scope};
use flex_odbc_test_harness::*;
use flex_odbc_test_support::EnvGuard;

const HARNESS: &str = env!("CARGO_BIN_EXE_flex-odbc-test-harness");

const ENV_BASE: &str = "FLEX_ODBC_HARNESS_CONNECTION_STRING";
const ENV_LIFECYCLE: &str = "FLEX_ODBC_HARNESS_LIFECYCLE_CONNECTION_STRING";
const ENV_REPLAY: &str = "FLEX_ODBC_HARNESS_REPLAY_CONNECTION_STRING";
const ENV_QUERIES: &str = "FLEX_ODBC_HARNESS_QUERIES_CONNECTION_STRING";
const ENV_PARAMETERS: &str = "FLEX_ODBC_HARNESS_PARAMETERS_CONNECTION_STRING";

fn mock_path() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_flex-odbc-mock-sidecar"))
}

fn sidecar_command(path: &Path) -> String {
    format!("\"{}\"", path.display())
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn parse(text: &str) -> ConnectionString {
    ConnectionString::parse(text).unwrap_or_else(|error| panic!("parse {text:?}: {error}"))
}

fn key_count(parsed: &ConnectionString, key: &str) -> usize {
    parsed
        .iter()
        .filter(|(name, _)| name.eq_ignore_ascii_case(key))
        .count()
}

fn dsn_seed(name: &str, driver: &str, pairs: &[(&str, &str)]) -> UserDsnSeed {
    let values: BTreeMap<String, String> = pairs
        .iter()
        .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
        .collect();
    UserDsnSeed {
        name: name.to_owned(),
        driver: driver.to_owned(),
        values,
    }
}

fn resolve_err(inputs: &ConnectionInputs) -> String {
    match resolve_connections(inputs) {
        Ok(_) => panic!("expected resolve_connections to reject an invalid input"),
        Err(error) => error,
    }
}

/// Spawn the harness with ambient sidecar, connection, and mock controls
/// removed, so each test controls its own environment.
fn clean_cli(arguments: &[&str]) -> Command {
    let mut command = Command::new(HARNESS);
    command.args(arguments);
    for name in [
        "FLEX_ODBC_CONFORMANCE_SIDECARS",
        ENV_BASE,
        ENV_LIFECYCLE,
        ENV_REPLAY,
        ENV_QUERIES,
        ENV_PARAMETERS,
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

fn read_report(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

fn assert_no_secret(text: &str, secrets: &[&str], context: &str) {
    for secret in secrets {
        assert!(
            !text.contains(secret),
            "{context} must not contain credential {secret:?}: {text}"
        );
    }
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
            stderr.contains(term),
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

#[test]
fn parse_dsn_key_requires_key_value_form_without_echoing_values() {
    assert_eq!(
        parse_dsn_key("Server=example"),
        Ok(("Server".to_owned(), "example".to_owned()))
    );
    assert_eq!(
        parse_dsn_key("Token=a=b"),
        Ok(("Token".to_owned(), "a=b".to_owned()))
    );
    assert_eq!(
        parse_dsn_key("Empty="),
        Ok(("Empty".to_owned(), String::new()))
    );

    let missing = parse_dsn_key("SECRETVAL9x").expect_err("a pair without '=' must be rejected");
    assert!(
        missing.contains("--dsn-key"),
        "the error must name --dsn-key: {missing}"
    );
    assert!(
        missing.contains("KEY=VALUE"),
        "the error must name the KEY=VALUE form: {missing}"
    );
    assert!(
        !missing.contains("SECRETVAL9x"),
        "the error must not echo the value: {missing}"
    );

    let empty_key = parse_dsn_key("=SECRETVAL9x").expect_err("an empty key must be rejected");
    assert!(
        empty_key.contains("--dsn-key"),
        "the error must name --dsn-key: {empty_key}"
    );
    assert!(
        empty_key.contains("KEY=VALUE"),
        "the error must name the KEY=VALUE form: {empty_key}"
    );
    assert!(
        !empty_key.contains("SECRETVAL9x"),
        "the error must not echo the value: {empty_key}"
    );
}

#[test]
fn resolve_connections_defaults_base_and_tier_overrides() {
    assert_eq!(
        DEFAULT_LIFECYCLE_CONNECTION_STRING,
        "DSN=mock;UID=user;PWD=secret;"
    );
    assert_eq!(DEFAULT_REPLAY_CONNECTION_STRING, "DSN=replay;");
    assert_eq!(DEFAULT_QUERIES_CONNECTION_STRING, "DSN=queries;");
    assert_eq!(DEFAULT_PARAMETERS_CONNECTION_STRING, "DSN=parameters;");

    let strings = ConnectionStrings::default();
    assert_eq!(strings.lifecycle, DEFAULT_LIFECYCLE_CONNECTION_STRING);
    assert_eq!(strings.replay, DEFAULT_REPLAY_CONNECTION_STRING);
    assert_eq!(strings.queries, DEFAULT_QUERIES_CONNECTION_STRING);
    assert_eq!(strings.parameters, DEFAULT_PARAMETERS_CONNECTION_STRING);

    let defaults = resolve_connections(&ConnectionInputs::default()).expect("defaults resolve");
    assert_eq!(
        defaults.strings.lifecycle,
        DEFAULT_LIFECYCLE_CONNECTION_STRING
    );
    assert_eq!(defaults.strings.replay, DEFAULT_REPLAY_CONNECTION_STRING);
    assert_eq!(defaults.strings.queries, DEFAULT_QUERIES_CONNECTION_STRING);
    assert_eq!(
        defaults.strings.parameters,
        DEFAULT_PARAMETERS_CONNECTION_STRING
    );
    assert!(defaults.user_dsn.is_none());

    let base = "DSN=base;Server=example;UID=u;PWD=p;";
    let resolved = resolve_connections(&ConnectionInputs {
        base: Some(base.to_owned()),
        ..ConnectionInputs::default()
    })
    .expect("base resolves");
    assert_eq!(resolved.strings.lifecycle, base);
    assert_eq!(resolved.strings.replay, base);
    assert_eq!(resolved.strings.queries, base);
    assert_eq!(resolved.strings.parameters, base);
    assert!(resolved.user_dsn.is_none());

    let overridden = resolve_connections(&ConnectionInputs {
        base: Some("DSN=base;".to_owned()),
        lifecycle: Some("DSN=lifecycle;".to_owned()),
        replay: Some("DSN=replay-override;".to_owned()),
        queries: Some("DSN=queries-override;".to_owned()),
        parameters: Some("DSN=parameters-override;".to_owned()),
        ..ConnectionInputs::default()
    })
    .expect("tier overrides resolve");
    assert_eq!(overridden.strings.lifecycle, "DSN=lifecycle;");
    assert_eq!(overridden.strings.replay, "DSN=replay-override;");
    assert_eq!(overridden.strings.queries, "DSN=queries-override;");
    assert_eq!(overridden.strings.parameters, "DSN=parameters-override;");

    let lone = resolve_connections(&ConnectionInputs {
        queries: Some("DSN=q;".to_owned()),
        ..ConnectionInputs::default()
    })
    .expect("a lone tier override resolves");
    assert_eq!(lone.strings.queries, "DSN=q;");
    assert_eq!(lone.strings.lifecycle, DEFAULT_LIFECYCLE_CONNECTION_STRING);
    assert_eq!(lone.strings.replay, DEFAULT_REPLAY_CONNECTION_STRING);
    assert_eq!(
        lone.strings.parameters,
        DEFAULT_PARAMETERS_CONNECTION_STRING
    );
}

#[test]
fn resolve_connections_applies_dsn_keys_to_the_base_only() {
    let resolved = resolve_connections(&ConnectionInputs {
        base: Some("DSN=base;uid=alice;Server=old;".to_owned()),
        lifecycle: Some("DSN=lifecycle;PWD=keep;".to_owned()),
        dsn_keys: vec![
            ("UID".to_owned(), "bob".to_owned()),
            ("Server".to_owned(), "new".to_owned()),
            ("Extra".to_owned(), "1".to_owned()),
            ("uid".to_owned(), "carol".to_owned()),
        ],
        ..ConnectionInputs::default()
    })
    .expect("dsn keys resolve");

    assert_eq!(resolved.strings.lifecycle, "DSN=lifecycle;PWD=keep;");
    for tier in [
        &resolved.strings.replay,
        &resolved.strings.queries,
        &resolved.strings.parameters,
    ] {
        let parsed = parse(tier);
        assert_eq!(parsed.get("DSN"), Some("base"));
        assert_eq!(parsed.get("UID"), Some("carol"), "later duplicate wins");
        assert_eq!(parsed.get("Server"), Some("new"));
        assert_eq!(parsed.get("Extra"), Some("1"));
        assert_eq!(key_count(&parsed, "UID"), 1, "no duplicate key: {tier}");
    }

    let pairs_only = resolve_connections(&ConnectionInputs {
        dsn_keys: vec![
            ("Server".to_owned(), "s".to_owned()),
            ("UID".to_owned(), "u".to_owned()),
            ("Server".to_owned(), "s2".to_owned()),
        ],
        parameters: Some("DSN=params-only;".to_owned()),
        ..ConnectionInputs::default()
    })
    .expect("pairs form the base");

    assert_eq!(pairs_only.strings.parameters, "DSN=params-only;");
    for tier in [
        &pairs_only.strings.lifecycle,
        &pairs_only.strings.replay,
        &pairs_only.strings.queries,
    ] {
        let parsed = parse(tier);
        assert_eq!(parsed.get("Server"), Some("s2"));
        assert_eq!(parsed.get("UID"), Some("u"));
        assert_eq!(key_count(&parsed, "Server"), 1, "no duplicate key: {tier}");
        assert_eq!(parsed.get("DSN"), None, "the tier default is replaced");
    }
}

#[test]
fn resolve_connections_builds_the_user_dsn_seed_and_overrides() {
    let resolved = resolve_connections(&ConnectionInputs {
        base: Some(
            "DSN=ignored;DRIVER=my-driver;Server=old;UID=alice;PWD=secret;Application=app;"
                .to_owned(),
        ),
        dsn_keys: vec![
            ("Server".to_owned(), "new".to_owned()),
            ("PWD".to_owned(), "pw".to_owned()),
        ],
        user_dsn: Some("HarnessDsn".to_owned()),
        ..ConnectionInputs::default()
    })
    .expect("user dsn resolves");

    assert_eq!(resolved.strings.lifecycle, "DSN=HarnessDsn;");
    assert_eq!(resolved.strings.replay, "DSN=HarnessDsn;");
    assert_eq!(resolved.strings.queries, "DSN=HarnessDsn;");
    assert_eq!(resolved.strings.parameters, "DSN=HarnessDsn;");
    let seed = resolved.user_dsn.expect("a user DSN seed");
    assert_eq!(seed.name, "HarnessDsn");
    assert_eq!(seed.driver, "my-driver");
    assert_eq!(seed.values.get("Server").map(String::as_str), Some("new"));
    assert_eq!(seed.values.get("UID").map(String::as_str), Some("alice"));
    assert_eq!(seed.values.get("PWD").map(String::as_str), Some("pw"));
    assert_eq!(
        seed.values.get("Application").map(String::as_str),
        Some("app")
    );
    assert!(
        !seed
            .values
            .keys()
            .any(|key| key.eq_ignore_ascii_case("DSN")),
        "DSN must not be stored as a value: {:?}",
        seed.values
    );
    assert!(
        !seed
            .values
            .keys()
            .any(|key| key.eq_ignore_ascii_case("DRIVER")),
        "DRIVER must not be stored as a value: {:?}",
        seed.values
    );

    let default_driver = resolve_connections(&ConnectionInputs {
        base: Some("DSN=ignored;Server=example;".to_owned()),
        user_dsn: Some("HarnessDsn".to_owned()),
        ..ConnectionInputs::default()
    })
    .expect("default driver resolves");
    assert_eq!(default_driver.user_dsn.expect("a seed").driver, "flex-odbc");

    let empty_driver = resolve_connections(&ConnectionInputs {
        base: Some("DSN=ignored;DRIVER=;Server=example;".to_owned()),
        user_dsn: Some("HarnessDsn".to_owned()),
        ..ConnectionInputs::default()
    })
    .expect("an empty DRIVER falls back");
    assert_eq!(empty_driver.user_dsn.expect("a seed").driver, "flex-odbc");

    let no_base = resolve_connections(&ConnectionInputs {
        user_dsn: Some("SoloDsn".to_owned()),
        ..ConnectionInputs::default()
    })
    .expect("a solo user DSN resolves");
    assert_eq!(no_base.strings.lifecycle, "DSN=SoloDsn;");
    assert_eq!(no_base.strings.replay, "DSN=SoloDsn;");
    assert_eq!(no_base.strings.queries, "DSN=SoloDsn;");
    assert_eq!(no_base.strings.parameters, "DSN=SoloDsn;");
    let seed = no_base.user_dsn.expect("a seed");
    assert_eq!(seed.name, "SoloDsn");
    assert_eq!(seed.driver, "flex-odbc");
    assert!(
        seed.values.is_empty(),
        "no base supplies no values: {:?}",
        seed.values
    );

    let override_resolved = resolve_connections(&ConnectionInputs {
        base: Some("Server=example;UID=alice;".to_owned()),
        user_dsn: Some("HarnessDsn".to_owned()),
        queries: Some("DSN=queries-override;".to_owned()),
        ..ConnectionInputs::default()
    })
    .expect("tier override wins over user-dsn");
    assert_eq!(override_resolved.strings.queries, "DSN=queries-override;");
    assert_eq!(override_resolved.strings.lifecycle, "DSN=HarnessDsn;");
    assert_eq!(override_resolved.strings.replay, "DSN=HarnessDsn;");
    assert_eq!(override_resolved.strings.parameters, "DSN=HarnessDsn;");
    let seed = override_resolved.user_dsn.expect("a seed");
    assert_eq!(
        seed.values.get("Server").map(String::as_str),
        Some("example")
    );
    assert_eq!(seed.values.get("UID").map(String::as_str), Some("alice"));

    let maximum_name = "a".repeat(32);
    assert!(
        resolve_connections(&ConnectionInputs {
            user_dsn: Some(maximum_name),
            ..ConnectionInputs::default()
        })
        .is_ok(),
        "a 32-character DSN name is valid"
    );
}

#[test]
fn resolve_connections_rejects_invalid_user_dsn_names() {
    let too_long = "a".repeat(33);
    let names = [
        "",
        "   ",
        " leading",
        "bad;name",
        "bad\\name",
        "bad@name",
        "bad(name)",
        "bad=name",
        too_long.as_str(),
    ];
    for name in names {
        let error = resolve_err(&ConnectionInputs {
            user_dsn: Some(name.to_owned()),
            ..ConnectionInputs::default()
        });
        assert!(
            error.contains("--user-dsn"),
            "the error for {name:?} must name --user-dsn: {error}"
        );
    }
}

#[test]
fn connection_inputs_from_env_reads_five_variables_and_treats_empty_as_unset() {
    let env = EnvGuard::new();
    env.set(ENV_BASE, "DSN=envbase;UID=u;PWD=p;");
    env.set(ENV_LIFECYCLE, "DSN=envlc;");
    env.set(ENV_REPLAY, "DSN=envreplay;");
    env.set(ENV_QUERIES, "DSN=envqueries;");
    env.set(ENV_PARAMETERS, "DSN=envparams;");

    let inputs = connection_inputs_from_env();
    assert_eq!(inputs.base.as_deref(), Some("DSN=envbase;UID=u;PWD=p;"));
    assert_eq!(inputs.lifecycle.as_deref(), Some("DSN=envlc;"));
    assert_eq!(inputs.replay.as_deref(), Some("DSN=envreplay;"));
    assert_eq!(inputs.queries.as_deref(), Some("DSN=envqueries;"));
    assert_eq!(inputs.parameters.as_deref(), Some("DSN=envparams;"));
    assert!(inputs.dsn_keys.is_empty());
    assert!(inputs.user_dsn.is_none());

    env.set(ENV_BASE, "");
    env.set(ENV_LIFECYCLE, "");
    env.set(ENV_QUERIES, "");
    let inputs = connection_inputs_from_env();
    assert_eq!(inputs.base, None, "an empty base env var is unset");
    assert_eq!(inputs.lifecycle, None, "an empty tier env var is unset");
    assert_eq!(inputs.queries, None, "an empty tier env var is unset");
    assert_eq!(inputs.replay.as_deref(), Some("DSN=envreplay;"));
    assert_eq!(inputs.parameters.as_deref(), Some("DSN=envparams;"));

    // With only a base env var set, the base applies to every tier.
    let base_only = EnvGuard::new();
    base_only.remove(ENV_LIFECYCLE);
    base_only.remove(ENV_REPLAY);
    base_only.remove(ENV_QUERIES);
    base_only.remove(ENV_PARAMETERS);
    base_only.set(ENV_BASE, "DSN=onlybase;UID=u;PWD=p;");
    let resolved = resolve_connections(&connection_inputs_from_env())
        .expect("the env base resolves to every tier");
    assert_eq!(resolved.strings.lifecycle, "DSN=onlybase;UID=u;PWD=p;");
    assert_eq!(resolved.strings.replay, "DSN=onlybase;UID=u;PWD=p;");
    assert_eq!(resolved.strings.queries, "DSN=onlybase;UID=u;PWD=p;");
    assert_eq!(resolved.strings.parameters, "DSN=onlybase;UID=u;PWD=p;");
}

#[test]
fn is_bundled_mock_sidecar_matches_only_the_mock_stem() {
    for command in [
        "flex-odbc-mock-sidecar",
        "flex-odbc-mock-sidecar.exe",
        "FLEX-ODBC-MOCK-SIDECAR.EXE",
        r"C:\target\debug\flex-odbc-mock-sidecar.exe",
        r#""C:\Program Files\flex-odbc\flex-odbc-mock-sidecar.exe""#,
        r#""C:\Program Files\flex-odbc\flex-odbc-mock-sidecar.exe" --bind 127.0.0.1:0"#,
        r"C:\target\debug\flex-odbc-mock-sidecar.exe --bind 127.0.0.1:0",
    ] {
        assert!(
            is_bundled_mock_sidecar(command),
            "{command:?} must select mock mode"
        );
    }
    for command in [
        "",
        "java -jar samples\\java-sample\\target\\java-sidecar.jar",
        "dotnet samples\\csharp-sample\\src\\bin\\Debug\\net10.0\\CSharpSidecar.dll",
        r"dotnet C:\tools\flex-odbc-mock-sidecar.exe",
        "flex-odbc-mock-sidecar-other.exe",
        "not-flex-odbc-mock-sidecar.exe",
        r#""C:\Program Files\java\java.exe" -jar sidecar.jar"#,
    ] {
        assert!(
            !is_bundled_mock_sidecar(command),
            "{command:?} must select real-driver mode"
        );
    }
}

#[test]
fn cli_connection_flag_validation_precedes_server_start() {
    const SECRET: &str = "SECRETVAL9x";
    const VALUE: &str = "DSN=hidden-dsn-9x;PWD=SECRETVAL9x;";
    const NO_SERVER: &str = "could not start";

    assert_usage_error(
        &[
            "--library",
            "--sidecar",
            "definitely-not-a-sidecar-9x",
            "--replay",
            "--queries-connection-string",
            VALUE,
        ],
        &["--queries-connection-string", "query-bearing"],
        &[SECRET, "hidden-dsn-9x", NO_SERVER],
    );

    assert_usage_error(
        &[
            "--library",
            "--sidecar",
            "definitely-not-a-sidecar-9x",
            "--replay",
            "--parameters-connection-string",
            VALUE,
        ],
        &["--parameters-connection-string", "parameter-bearing"],
        &[SECRET, "hidden-dsn-9x", NO_SERVER],
    );

    assert_usage_error(
        &[
            "--library",
            "--sidecar",
            "definitely-not-a-sidecar-9x",
            "--queries",
            "--replay-connection-string",
            VALUE,
        ],
        &["--replay-connection-string", "replay-bearing"],
        &[SECRET, "hidden-dsn-9x", NO_SERVER],
    );

    assert_usage_error(
        &[
            "--dm",
            "--dsn",
            "flex-odbc Test",
            "--connection-string",
            VALUE,
        ],
        &["--connection-string", "--dm"],
        &[SECRET, "hidden-dsn-9x"],
    );

    for flag in [
        "--lifecycle-connection-string",
        "--replay-connection-string",
        "--queries-connection-string",
        "--parameters-connection-string",
    ] {
        assert_usage_error(
            &["--dm", "--dsn", "flex-odbc Test", flag, VALUE],
            &[flag, "--dm"],
            &[SECRET, "hidden-dsn-9x"],
        );
    }

    let dsn_key = format!("PWD={SECRET}");
    assert_usage_error(
        &[
            "--dm",
            "--dsn",
            "flex-odbc Test",
            "--dsn-key",
            dsn_key.as_str(),
        ],
        &["--dsn-key", "--dm"],
        &[SECRET],
    );

    assert_usage_error(
        &[
            "--dm",
            "--dsn",
            "flex-odbc Test",
            "--user-dsn",
            "HarnessDmDsn",
        ],
        &["--user-dsn", "--dm"],
        &[],
    );

    assert_usage_error(
        &[
            "--library",
            "--sidecar",
            "definitely-not-a-sidecar-9x",
            "--queries",
            "--dsn-key",
            SECRET,
        ],
        &["--dsn-key", "KEY=VALUE"],
        &[SECRET, NO_SERVER],
    );

    let empty_key = format!("={SECRET}");
    assert_usage_error(
        &[
            "--library",
            "--sidecar",
            "definitely-not-a-sidecar-9x",
            "--queries",
            "--dsn-key",
            empty_key.as_str(),
        ],
        &["--dsn-key", "KEY=VALUE"],
        &[SECRET, NO_SERVER],
    );

    assert_usage_error(
        &[
            "--library",
            "--sidecar",
            "definitely-not-a-sidecar-9x",
            "--queries",
            "--user-dsn",
            "bad;name",
        ],
        &["--user-dsn"],
        &[NO_SERVER],
    );
}

#[test]
fn user_dsn_fixture_installs_under_isolated_root_and_drops_cleanly() {
    let env = EnvGuard::new();
    let previous = r"SOFTWARE\FlexOdbcTests\previous-root-9x";
    env.set(ODBCINI_ROOT_ENV, previous);

    let seed = dsn_seed(
        "HarnessDsn",
        "flex-odbc",
        &[("Server", "example"), ("UID", "alice"), ("PWD", "secret")],
    );
    let fixture = UserDsnFixture::install(&seed).expect("install the user DSN fixture");
    let root = std::env::var(ODBCINI_ROOT_ENV).expect("the fixture sets the isolated root");
    let expected_prefix = format!(
        r"SOFTWARE\FlexOdbcTests\harness-dsn-{}-",
        std::process::id()
    );
    assert!(
        root.starts_with(&expected_prefix),
        "unexpected root {root:?}; expected prefix {expected_prefix:?}"
    );

    let ini = OdbcIni::from_env();
    let entry = ini
        .read_dsn(&seed.name)
        .expect("read the installed user DSN")
        .expect("the user DSN exists");
    assert_eq!(entry.driver(), Some("flex-odbc"));
    assert_eq!(entry.get("Server"), Some("example"));
    assert_eq!(entry.get("UID"), Some("alice"));
    assert_eq!(entry.get("PWD"), Some("secret"));
    assert!(
        ini.data_sources(Scope::User)
            .expect("read ODBC Data Sources")
            .contains_key(&seed.name),
        "the DSN is listed in ODBC Data Sources"
    );

    drop(fixture);
    assert_eq!(
        std::env::var_os(ODBCINI_ROOT_ENV),
        Some(OsString::from(previous)),
        "Drop restores the previous root"
    );

    let probe = EnvGuard::new();
    probe.set(ODBCINI_ROOT_ENV, root.as_str());
    let ini = OdbcIni::from_env();
    assert!(
        ini.read_dsn(&seed.name).expect("read after drop").is_none(),
        "Drop removes the registry tree"
    );
    assert!(
        !ini.data_sources(Scope::User)
            .expect("read ODBC Data Sources after drop")
            .contains_key(&seed.name),
        "Drop removes the data source listing"
    );
}

#[test]
fn user_dsn_fixture_removes_env_when_no_previous_root_existed() {
    let env = EnvGuard::new();
    env.remove(ODBCINI_ROOT_ENV);

    let seed = dsn_seed(
        "HarnessDsnNoPrevious",
        "flex-odbc",
        &[("Server", "example")],
    );
    let fixture = UserDsnFixture::install(&seed).expect("install the user DSN fixture");
    let root = std::env::var(ODBCINI_ROOT_ENV).expect("the fixture sets the isolated root");
    drop(fixture);
    assert_eq!(
        std::env::var_os(ODBCINI_ROOT_ENV),
        None,
        "Drop removes a variable the fixture introduced"
    );

    let probe = EnvGuard::new();
    probe.set(ODBCINI_ROOT_ENV, root.as_str());
    let ini = OdbcIni::from_env();
    assert!(
        ini.read_dsn(&seed.name).expect("read after drop").is_none(),
        "Drop removes the registry tree"
    );
}

#[test]
fn lifecycle_mock_gate_switches_between_mock_and_real_driver_modes() {
    let mock = mock_path();
    let custom_real = "DSN=real;Server=example;UID=u;PWD=p;";

    // Mock mode with the default string keeps the current mock assertions.
    {
        let config = SidecarConfig::new(&mock);
        run_ok_path(
            &LibraryDriver::default(),
            &config,
            Expectations {
                report: false,
                pidfile: false,
                mock: true,
            },
        );
    }

    // Mock mode checks the exact echo of the configured string and the
    // wire-redacted report line of that same string.
    {
        let mut config = SidecarConfig::new(&mock);
        config.set_connection_string(custom_real);
        run_ok_path(
            &LibraryDriver::default(),
            &config,
            Expectations {
                report: true,
                pidfile: false,
                mock: true,
            },
        );
    }

    // Real-driver mode accepts the configured string without the exact echo.
    {
        let mut config = SidecarConfig::new(&mock);
        config.set_connection_string(custom_real);
        run_ok_path(
            &LibraryDriver::default(),
            &config,
            Expectations {
                report: false,
                pidfile: false,
                mock: false,
            },
        );
    }

    // Real-driver mode accepts SQL_SUCCESS_WITH_INFO from a connect warning.
    {
        let mut config = SidecarConfig::new(&mock);
        config.set_mode("connect-success-with-info");
        config.set_connection_string(custom_real);
        run_ok_path(
            &LibraryDriver::default(),
            &config,
            Expectations {
                report: false,
                pidfile: false,
                mock: false,
            },
        );
        config.clear_mode();
    }

    // Real-driver mode resolves a registered DSN and calls SQLConnect with it.
    {
        let mut config = SidecarConfig::new(&mock);
        config.set_connection_string("DSN=HarnessReal;UID=ru;PWD=rp;Server=example;");
        let seed = dsn_seed(
            "HarnessReal",
            "flex-odbc",
            &[("Server", "example"), ("UID", "ru"), ("PWD", "rp")],
        );
        let _fixture = UserDsnFixture::install(&seed).expect("install the real user DSN fixture");
        run_ok_path(
            &LibraryDriver::default(),
            &config,
            Expectations {
                report: false,
                pidfile: false,
                mock: false,
            },
        );
    }

    // Real-driver mode with no DSN skips the SQLConnect step.
    {
        let mut config = SidecarConfig::new(&mock);
        config.set_connection_string("Server=example;UID=u;PWD=p;");
        run_ok_path(
            &LibraryDriver::default(),
            &config,
            Expectations {
                report: false,
                pidfile: false,
                mock: false,
            },
        );
    }

    // Mock mode's exact-echo assertion rejects a DSN-resolved string. Keep
    // this last: the caught panic leaves that run's environment un-freed.
    {
        let mut config = SidecarConfig::new(&mock);
        config.set_connection_string("DSN=HarnessMockGate;");
        let seed = dsn_seed(
            "HarnessMockGate",
            "flex-odbc",
            &[("Server", "example"), ("UID", "u"), ("PWD", "p")],
        );
        let _fixture = UserDsnFixture::install(&seed).expect("install the mock-gate DSN fixture");
        let outcome = catch_unwind(AssertUnwindSafe(|| {
            run_ok_path(
                &LibraryDriver::default(),
                &config,
                Expectations {
                    report: false,
                    pidfile: false,
                    mock: true,
                },
            );
        }));
        assert!(
            outcome.is_err(),
            "mock-mode exact echo must reject the DSN-resolved connection string"
        );
    }
}

#[test]
fn cli_connection_strings_and_user_dsn_end_to_end() {
    let temp = tempfile::tempdir().expect("tempdir");
    let mock = mock_path();
    let bundled = sidecar_command(&mock);

    // Base connection string reaches lifecycle; the query override reaches the
    // query tier.
    let report = temp.path().join("connection-tier-report.txt");
    let base = "DSN=base;Server=basesrv;UID=baseuser;PWD=basepw9x;";
    let queries = "DSN=qcustom;Server=qsrv;UID=qu;PWD=qpw9x;";
    let output = clean_cli(&[
        "--library",
        "--sidecar",
        bundled.as_str(),
        "--queries",
        "--case",
        "customer_types",
        "--connection-string",
        base,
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
        "custom connection strings must pass: stdout:\n{stdout}\nstderr:\n{stderr}"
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
    let report_text = read_report(&report);
    assert!(
        report_text
            .lines()
            .filter(|line| *line == "DSN=base;Server=basesrv;UID=baseuser;")
            .count()
            >= 2,
        "lifecycle base string missing from report: {report_text:?}"
    );
    assert!(
        report_text
            .lines()
            .any(|line| line == "DSN=qcustom;Server=qsrv;UID=qu;"),
        "query override missing from report: {report_text:?}"
    );
    assert_no_secret(
        &format!("{stdout}\n{stderr}\n{report_text}"),
        &["basepw9x", "qpw9x"],
        "the custom connection-string run",
    );

    // A copied mock binary under another name is real-driver mode: --user-dsn
    // registers the DSN (seeded after --dsn-key) and the host resolves it.
    let renamed = temp
        .path()
        .join(format!("renamed-sidecar{}", std::env::consts::EXE_SUFFIX));
    std::fs::copy(&mock, &renamed).expect("copy the mock sidecar under another name");
    let renamed_command = sidecar_command(&renamed);
    let report = temp.path().join("user-dsn-real-report.txt");
    let user_dsn_args = [
        "--library",
        "--sidecar",
        renamed_command.as_str(),
        "--queries",
        "--case",
        "customer_types",
        "--connection-string",
        "Server=dsnsrv;UID=dsnu;",
        "--dsn-key",
        "PWD=dsnpw9x",
        "--user-dsn",
        "HarnessCliDsn",
    ];
    let output = clean_cli(&user_dsn_args)
        .env("MOCK_SIDECAR_REPORT", &report)
        .output()
        .expect("run the harness CLI");
    let stdout = text(&output.stdout);
    let stderr = text(&output.stderr);
    assert!(
        output.status.success(),
        "real-driver mode must accept a user DSN: stdout:\n{stdout}\nstderr:\n{stderr}"
    );
    let report_text = read_report(&report);
    let dsn_line = report_text
        .lines()
        .find(|line| line.contains("DSN=HarnessCliDsn"))
        .unwrap_or_else(|| panic!("report has no resolved DSN line: {report_text:?}"));
    for needle in [
        "DSN=HarnessCliDsn",
        "DRIVER=flex-odbc",
        "Server=dsnsrv",
        "UID=dsnu",
    ] {
        assert!(
            dsn_line.contains(needle),
            "resolved DSN line {dsn_line:?} must contain {needle:?}"
        );
    }
    assert!(
        !dsn_line.contains("PWD="),
        "the structured Basic wire string must omit PWD: {dsn_line:?}"
    );
    assert_no_secret(
        &format!("{stdout}\n{stderr}\n{report_text}"),
        &["dsnpw9x"],
        "the user-DSN real-driver run",
    );

    // The same invocation with the bundled mock name selects mock mode, whose
    // exact-echo assertion rejects the DSN-resolved string.
    let report = temp.path().join("user-dsn-mock-report.txt");
    let bundled_user_dsn_args = [
        "--library",
        "--sidecar",
        bundled.as_str(),
        "--queries",
        "--case",
        "customer_types",
        "--connection-string",
        "Server=dsnsrv;UID=dsnu;",
        "--dsn-key",
        "PWD=dsnpw9x",
        "--user-dsn",
        "HarnessCliDsn",
    ];
    let output = clean_cli(&bundled_user_dsn_args)
        .env("MOCK_SIDECAR_REPORT", &report)
        .output()
        .expect("run the harness CLI");
    let stdout = text(&output.stdout);
    let stderr = text(&output.stderr);
    assert!(
        !output.status.success(),
        "the bundled mock name must select mock mode and reject the DSN-resolved exact echo: stdout:\n{stdout}\nstderr:\n{stderr}"
    );
    assert!(
        stdout
            .lines()
            .any(|line| line == "SUMMARY tier=lifecycle passed=0 failed=1"),
        "mock-mode lifecycle must fail the exact echo: {stdout}"
    );
    assert_no_secret(
        &format!("{stdout}\n{stderr}\n{}", read_report(&report)),
        &["dsnpw9x"],
        "the user-DSN mock-mode run",
    );

    // The replay tier uses the configured replay connection string.
    let report = temp.path().join("replay-tier-report.txt");
    let replay = "DSN=rcreplay;Server=rs;UID=ru;PWD=rpreplaypw9x;";
    let output = clean_cli(&[
        "--library",
        "--sidecar",
        bundled.as_str(),
        "--replay",
        "--scenario",
        "connect_reconnect",
        "--replay-connection-string",
        replay,
    ])
    .env("MOCK_SIDECAR_REPORT", &report)
    .output()
    .expect("run the harness CLI");
    let stdout = text(&output.stdout);
    let stderr = text(&output.stderr);
    assert!(
        output.status.success(),
        "the replay connection string must pass: stdout:\n{stdout}\nstderr:\n{stderr}"
    );
    assert!(
        stdout
            .lines()
            .any(|line| line == "SUMMARY tier=replay passed=1 failed=0 pending=0 skipped=0"),
        "{stdout}"
    );
    let report_text = read_report(&report);
    assert!(
        report_text
            .lines()
            .any(|line| line == "DSN=rcreplay;Server=rs;UID=ru;"),
        "replay connection string missing from report: {report_text:?}"
    );
    assert_no_secret(
        &format!("{stdout}\n{stderr}\n{report_text}"),
        &["rpreplaypw9x"],
        "the replay connection-string run",
    );
}

#[test]
fn cli_connection_precedence_merges_environment_and_flags() {
    let temp = tempfile::tempdir().expect("tempdir");
    let mock = mock_path();
    let bundled = sidecar_command(&mock);

    let env_base = "DSN=envbase;Server=eb;UID=eu;PWD=envbasepw9x;";
    let env_queries = "DSN=envquery;Server=eq;UID=equ;PWD=envquerypw9x;";
    let cli_base = "DSN=clibase;Server=cb;UID=cu;PWD=clibasepw9x;";

    // Base CLI overrides base env; tier env overrides base CLI.
    let report = temp.path().join("precedence-base-report.txt");
    let output = clean_cli(&[
        "--library",
        "--sidecar",
        bundled.as_str(),
        "--queries",
        "--case",
        "customer_types",
        "--connection-string",
        cli_base,
    ])
    .env(ENV_BASE, env_base)
    .env(ENV_QUERIES, env_queries)
    .env("MOCK_SIDECAR_REPORT", &report)
    .output()
    .expect("run the harness CLI");
    let stdout = text(&output.stdout);
    let stderr = text(&output.stderr);
    assert!(
        output.status.success(),
        "merged connection strings must pass: stdout:\n{stdout}\nstderr:\n{stderr}"
    );
    let report_text = read_report(&report);
    assert!(
        report_text
            .lines()
            .filter(|line| *line == "DSN=clibase;Server=cb;UID=cu;")
            .count()
            >= 2,
        "the CLI base must override the env base for lifecycle: {report_text:?}"
    );
    assert!(
        report_text
            .lines()
            .any(|line| line == "DSN=envquery;Server=eq;UID=equ;"),
        "the queries env var must override the base for the query tier: {report_text:?}"
    );
    assert!(
        !report_text.contains("DSN=envbase"),
        "the overridden env base must not be used: {report_text:?}"
    );
    assert_no_secret(
        &format!("{stdout}\n{stderr}\n{report_text}"),
        &["envbasepw9x", "envquerypw9x", "clibasepw9x"],
        "the precedence run",
    );

    // Tier CLI flags override tier env vars; the lifecycle flag is valid on a
    // non-DM run and reaches the lifecycle.
    let report = temp.path().join("precedence-cli-report.txt");
    let cli_lifecycle = "DSN=clilc;Server=lb;UID=lu;PWD=clilcpw9x;";
    let cli_queries = "DSN=cliquery;Server=cq;UID=cqu;PWD=cliquerypw9x;";
    let output = clean_cli(&[
        "--library",
        "--sidecar",
        bundled.as_str(),
        "--queries",
        "--case",
        "customer_types",
        "--connection-string",
        cli_base,
        "--lifecycle-connection-string",
        cli_lifecycle,
        "--queries-connection-string",
        cli_queries,
    ])
    .env(ENV_BASE, env_base)
    .env(ENV_QUERIES, env_queries)
    .env("MOCK_SIDECAR_REPORT", &report)
    .output()
    .expect("run the harness CLI");
    let stdout = text(&output.stdout);
    let stderr = text(&output.stderr);
    assert!(
        output.status.success(),
        "tier CLI flags must pass: stdout:\n{stdout}\nstderr:\n{stderr}"
    );
    let report_text = read_report(&report);
    assert!(
        report_text
            .lines()
            .filter(|line| *line == "DSN=clilc;Server=lb;UID=lu;")
            .count()
            >= 2,
        "the lifecycle flag must reach the lifecycle: {report_text:?}"
    );
    assert!(
        report_text
            .lines()
            .any(|line| line == "DSN=cliquery;Server=cq;UID=cqu;"),
        "the queries flag must override the queries env var: {report_text:?}"
    );
    assert!(
        !report_text.contains("DSN=envquery") && !report_text.contains("DSN=clibase"),
        "overridden values must not be used: {report_text:?}"
    );
    assert_no_secret(
        &format!("{stdout}\n{stderr}\n{report_text}"),
        &[
            "envbasepw9x",
            "envquerypw9x",
            "clibasepw9x",
            "clilcpw9x",
            "cliquerypw9x",
        ],
        "the tier-flag precedence run",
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

    // Mock sidecar with the default strings; non-selected tier env vars are
    // ignored without error.
    let temp = tempfile::tempdir().expect("tempdir");
    let report = temp.path().join("defaults-report.txt");
    let mock = mock_path();
    let bundled = sidecar_command(&mock);
    let output = clean_cli(&[
        "--library",
        "--sidecar",
        bundled.as_str(),
        "--queries",
        "--case",
        "customer_types",
    ])
    .env("MOCK_SIDECAR_REPORT", &report)
    .env(ENV_REPLAY, "DSN=ignored-replay;")
    .env(ENV_PARAMETERS, "DSN=ignored-parameters;")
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
    let report_text = read_report(&report);
    assert!(
        report_text
            .lines()
            .filter(|line| *line == "DSN=mock;UID=user;")
            .count()
            >= 2,
        "the default lifecycle connection string changed: {report_text:?}"
    );
    assert!(
        report_text.lines().any(|line| line == "DSN=queries;"),
        "the default query connection string changed: {report_text:?}"
    );
    assert!(
        !report_text.contains("ignored-replay") && !report_text.contains("ignored-parameters"),
        "a non-selected tier env var must be ignored: {report_text:?}"
    );
}
