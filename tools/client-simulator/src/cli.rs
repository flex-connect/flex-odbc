//! Command-line parsing and mode dispatch.

use std::path::{Path, PathBuf};

use flex_odbc_test_harness::{DllTrustRootsGuard, SidecarConfig};

use crate::direct::DirectBackend;
use crate::dm::DmBackend;
use crate::fixture::{self, Fixture};
use crate::replay::{self, Options};
use crate::scenarios;
use crate::trace::Trace;

/// The manifest the scenario commands use when `--manifest` is omitted.
const DEFAULT_MANIFEST: &str = "tools/client-simulator/power-bi/scenarios.json";

const USAGE: &str = "\
client-simulator — replay captured ODBC application traces against flex-odbc

Extract a compact fixture from a Windows Driver Manager trace:
  client-simulator extract --trace <SQL.LOG> [--thread <id>]... \
[--sessions last-table-selects|<id>,<id>,...] [--application <name>] \
[--mode <name>] --out <fixture.json>

Replay a named scenario from the manifest:
  client-simulator replay --scenario <name> [--manifest <path>] \
(--direct --library | --direct --dll <dll>) [--sidecar <cmd>]... \
[--summary] [--strict] [--check-data]

Replay a fixture directly against flex-odbc (no Driver Manager):
  client-simulator replay --fixture <fixture.json> \
(--direct --library | --direct --dll <dll>) [--sidecar <cmd>]... \
[--summary] [--strict] [--check-data]

Replay through the Windows Driver Manager (opt-in, needs a registered DSN):
  client-simulator replay --fixture <fixture.json> --dm --dsn <name> \
[--test-trust-dll <dll> --test-trust-roots <pem>] [--summary] [--strict] [--sample-sql]

List the validated scenarios in the manifest:
  client-simulator scenarios [--manifest <path>]

With --dm, --test-trust-dll preloads the feature-enabled test DLL and
--test-trust-roots injects the minted server certificate PEM through the
ADR 0008 decision 11 seam; both are required together. Without them the driver
trusts the Windows system store.

Direct mode is hermetic. For --fixture, `--sidecar` defaults to the Rust sample
sidecar in `target\\debug`; for --scenario it defaults to the mock sidecar
`target\\debug\\flex-odbc-mock-sidecar.exe`. With --direct --dll, the DLL must be
built with the `test-trust-roots` feature; the simulator injects the run's
fixture certificate into it just as it does for the linked library. DM mode
skips with a clear message when the DSN is not registered.";

/// One parsed command.
pub enum Command {
    Extract(ExtractArgs),
    Replay(ReplayArgs),
    Scenarios(ScenariosArgs),
    Help,
}

/// `extract` arguments.
pub struct ExtractArgs {
    pub trace: PathBuf,
    pub out: PathBuf,
    pub threads: Vec<String>,
    pub application: Option<String>,
    pub mode: Option<String>,
}

/// `scenarios` arguments.
pub struct ScenariosArgs {
    pub manifest: PathBuf,
}

/// `replay` arguments.
pub struct ReplayArgs {
    pub fixture: PathBuf,
    pub scenario: Option<String>,
    pub dll: Option<PathBuf>,
    pub sidecars: Vec<String>,
    pub summary: bool,
    pub strict: bool,
    pub check_data: bool,
    pub dm: bool,
    pub dsn: Option<String>,
    pub sample_sql: bool,
    pub test_trust_dll: Option<PathBuf>,
    pub test_trust_roots: Option<PathBuf>,
}

/// Parse and run the command line.
pub fn run(args: impl Iterator<Item = String>) -> Result<(), String> {
    match parse(args)? {
        Command::Help => {
            println!("{USAGE}");
            Ok(())
        }
        Command::Extract(args) => extract(&args),
        Command::Replay(args) => replay(&args),
        Command::Scenarios(args) => list_scenarios(&args),
    }
}

fn parse(mut args: impl Iterator<Item = String>) -> Result<Command, String> {
    let Some(command) = args.next() else {
        return Ok(Command::Help);
    };
    match command.as_str() {
        "extract" => parse_extract(args),
        "replay" => parse_replay(args),
        "scenarios" => parse_scenarios(args),
        "-h" | "--help" | "help" => Ok(Command::Help),
        other => Err(format!("unknown command '{other}'\n\n{USAGE}")),
    }
}

fn parse_extract(mut args: impl Iterator<Item = String>) -> Result<Command, String> {
    let mut trace = None;
    let mut out = None;
    let mut threads = Vec::new();
    let mut sessions = None;
    let mut application = None;
    let mut mode = None;

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--trace" => trace = Some(PathBuf::from(value(&mut args, "--trace")?)),
            "--out" => out = Some(PathBuf::from(value(&mut args, "--out")?)),
            "--thread" => threads.push(value(&mut args, "--thread")?),
            "--sessions" => sessions = Some(value(&mut args, "--sessions")?),
            "--application" => application = Some(value(&mut args, "--application")?),
            "--mode" => mode = Some(value(&mut args, "--mode")?),
            "-h" | "--help" => return Ok(Command::Help),
            other => return Err(format!("unknown extract argument '{other}'\n\n{USAGE}")),
        }
    }

    let trace = trace.ok_or_else(|| format!("extract requires --trace\n\n{USAGE}"))?;
    let out = out.ok_or_else(|| format!("extract requires --out\n\n{USAGE}"))?;
    if let Some(sessions) = &sessions
        && sessions != "last-table-selects"
    {
        let explicit: Vec<String> = sessions
            .split(',')
            .map(str::trim)
            .filter(|thread| !thread.is_empty())
            .map(str::to_owned)
            .collect();
        if explicit.is_empty() {
            return Err(format!(
                "--sessions '{sessions}' names no thread ids; use comma-separated ids or 'last-table-selects'"
            ));
        }
        threads.extend(explicit);
    }

    Ok(Command::Extract(ExtractArgs {
        trace,
        out,
        threads,
        application,
        mode,
    }))
}

fn parse_replay(mut args: impl Iterator<Item = String>) -> Result<Command, String> {
    let mut fixture = None;
    let mut scenario = None;
    let mut manifest = None;
    let mut direct = false;
    let mut library = false;
    let mut dll = None;
    let mut sidecars = Vec::new();
    let mut summary = false;
    let mut strict = false;
    let mut check_data = false;
    let mut dm = false;
    let mut dsn = None;
    let mut sample_sql = false;
    let mut test_trust_dll = None;
    let mut test_trust_roots = None;

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--fixture" => fixture = Some(PathBuf::from(value(&mut args, "--fixture")?)),
            "--scenario" => scenario = Some(value(&mut args, "--scenario")?),
            "--manifest" => manifest = Some(PathBuf::from(value(&mut args, "--manifest")?)),
            "--direct" => direct = true,
            "--library" => library = true,
            "--dll" => dll = Some(PathBuf::from(value(&mut args, "--dll")?)),
            "--sidecar" => sidecars.push(value(&mut args, "--sidecar")?),
            "--summary" => summary = true,
            "--strict" => strict = true,
            "--check-data" => check_data = true,
            "--dm" => dm = true,
            "--dsn" => dsn = Some(value(&mut args, "--dsn")?),
            "--sample-sql" => sample_sql = true,
            "--test-trust-dll" => {
                test_trust_dll = Some(PathBuf::from(value(&mut args, "--test-trust-dll")?));
            }
            "--test-trust-roots" => {
                test_trust_roots = Some(PathBuf::from(value(&mut args, "--test-trust-roots")?));
            }
            "-h" | "--help" => return Ok(Command::Help),
            other => return Err(format!("unknown replay argument '{other}'\n\n{USAGE}")),
        }
    }

    if fixture.is_some() && scenario.is_some() {
        return Err("choose exactly one of --fixture or --scenario".to_owned());
    }
    if scenario.is_none() && manifest.is_some() {
        return Err("--manifest requires --scenario".to_owned());
    }
    let manifest = manifest.unwrap_or_else(default_manifest_path);
    let fixture = resolve_fixture(fixture, scenario.as_deref(), &manifest)?;
    if test_trust_dll.is_some() != test_trust_roots.is_some() {
        return Err("--test-trust-dll and --test-trust-roots must be used together".to_owned());
    }
    if !dm && (test_trust_dll.is_some() || test_trust_roots.is_some()) {
        return Err("--test-trust-dll and --test-trust-roots require --dm".to_owned());
    }
    if dm {
        if direct || library || dll.is_some() || !sidecars.is_empty() {
            return Err(
                "--dm cannot be combined with --direct/--library/--dll/--sidecar".to_owned(),
            );
        }
        if dsn.is_none() {
            return Err(format!("--dm requires --dsn\n\n{USAGE}"));
        }
    } else {
        if !direct {
            return Err(format!("replay requires --direct or --dm\n\n{USAGE}"));
        }
        if library && dll.is_some() {
            return Err("choose exactly one of --library or --dll".to_owned());
        }
        if !library && dll.is_none() {
            return Err(format!(
                "--direct requires --library or --dll <path>\n\n{USAGE}"
            ));
        }
        if sample_sql {
            return Err(format!("--sample-sql requires --dm\n\n{USAGE}"));
        }
    }

    Ok(Command::Replay(ReplayArgs {
        fixture,
        scenario,
        dll,
        sidecars,
        summary,
        strict,
        check_data,
        dm,
        dsn,
        sample_sql,
        test_trust_dll,
        test_trust_roots,
    }))
}

fn parse_scenarios(mut args: impl Iterator<Item = String>) -> Result<Command, String> {
    let mut manifest = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--manifest" => manifest = Some(PathBuf::from(value(&mut args, "--manifest")?)),
            "-h" | "--help" => return Ok(Command::Help),
            other => return Err(format!("unknown scenarios argument '{other}'\n\n{USAGE}")),
        }
    }
    Ok(Command::Scenarios(ScenariosArgs {
        manifest: manifest.unwrap_or_else(default_manifest_path),
    }))
}

/// The manifest path used when `--manifest` is omitted, relative to the
/// working directory.
fn default_manifest_path() -> PathBuf {
    PathBuf::from(DEFAULT_MANIFEST)
}

/// Resolve `--fixture` or `--scenario`/`--manifest` to the fixture to replay.
fn resolve_fixture(
    fixture: Option<PathBuf>,
    scenario: Option<&str>,
    manifest: &Path,
) -> Result<PathBuf, String> {
    match (fixture, scenario) {
        (Some(fixture), None) => Ok(fixture),
        (None, Some(scenario)) => scenarios::resolve(manifest, scenario),
        (None, None) => Err(format!(
            "replay requires --fixture or --scenario\n\n{USAGE}"
        )),
        (Some(_), Some(_)) => unreachable!("the caller rejects --fixture with --scenario"),
    }
}

/// Inject the minted server certificate into the DLL the Driver Manager loads.
fn install_test_trust(dll: &Path, roots: &Path) -> Result<DllTrustRootsGuard, String> {
    let pem = std::fs::read(roots)
        .map_err(|error| format!("could not read {}: {error}", roots.display()))?;
    DllTrustRootsGuard::install_for(dll, &pem)
}

/// Inject the fixture's server certificate into a direct-mode DLL.
///
/// The fixture guard only reaches the linked SDK, so the loaded DLL gets the
/// same roots through its `test-trust-roots` seam. A DLL without the seam is
/// an explicit error before the replay starts.
fn install_direct_dll_trust(
    config: &SidecarConfig,
    dll: &Path,
) -> Result<Option<DllTrustRootsGuard>, String> {
    let Some(certificate) = config.server_certificate() else {
        return Ok(None);
    };
    install_test_trust(dll, certificate).map(Some)
}

fn value(args: &mut impl Iterator<Item = String>, flag: &str) -> Result<String, String> {
    args.next()
        .ok_or_else(|| format!("{flag} requires a value"))
}

fn extract(args: &ExtractArgs) -> Result<(), String> {
    let text = std::fs::read_to_string(&args.trace)
        .map_err(|error| format!("{}: {error}", args.trace.display()))?;
    let trace = Trace::parse(&text);
    if trace.calls().is_empty() {
        return Err(format!(
            "{}: no ENTER/EXIT blocks found; is this a Driver Manager trace?",
            args.trace.display()
        ));
    }

    let threads = if args.threads.is_empty() {
        trace.select_sessions(&[])?
    } else {
        trace.select_sessions(&args.threads)?
    };
    let mut captured_with =
        fixture::captured_with(&trace, args.application.as_deref(), args.mode.as_deref());
    captured_with.threads = threads.clone();
    let fixture = fixture::build(&trace, &threads, captured_with)?;
    fixture.save(&args.out)?;

    let steps: usize = fixture
        .sessions
        .iter()
        .map(|session| session.steps.len())
        .sum();
    println!(
        "wrote {}: {} session(s), {} step(s)",
        args.out.display(),
        fixture.sessions.len(),
        steps
    );
    for session in &fixture.sessions {
        println!(
            "  {} ({} {}) — {} steps",
            session.name,
            session.process,
            session.thread,
            session.steps.len()
        );
    }
    if !fixture.known_missing_functions.is_empty() {
        println!(
            "  known missing functions: {}",
            fixture.known_missing_functions.join(", ")
        );
    }
    Ok(())
}

fn replay(args: &ReplayArgs) -> Result<(), String> {
    let fixture = Fixture::load(&args.fixture)?;
    let options = Options {
        check_data: args.check_data,
        sample_sql: args.sample_sql,
    };

    if args.dm {
        // The Driver Manager loads the registered DLL in this process, so
        // preloading the same path and injecting roots reaches the module the
        // DM calls. The guard clears the roots after the replay.
        let _roots = match (&args.test_trust_dll, &args.test_trust_roots) {
            (Some(dll), Some(roots)) => Some(install_test_trust(dll, roots)?),
            _ => None,
        };
        let dsn = args.dsn.clone().unwrap_or_default();
        let mut backend = DmBackend::new(&dsn)?;
        let report = replay::run(&fixture, &mut backend, &options);
        report.print(args.summary);
        if report.skipped.is_some() {
            // A pre-connect FAIL is still a fixture/defect failure; DIFF and
            // PENDING do not fail a skipped DM session.
            return finish(report.counts().fail > 0, args.strict);
        }
        return finish(report.has_failures(args.strict), args.strict);
    }

    let sidecars = if args.sidecars.is_empty() {
        if args.scenario.is_some() {
            vec![default_mock_sidecar()?]
        } else {
            vec![default_sidecar()?]
        }
    } else {
        args.sidecars.clone()
    };

    let mut failed = false;
    for command in &sidecars {
        // The config sets FLEX_ODBC_ODBCINST_ROOT/FLEX_ODBC_SAMPLE_DATA and is
        // dropped (clearing them) before the next sidecar starts.
        let _config = SidecarConfig::from_command(command);
        // A loaded DLL has its own trust-root static: the fixture's in-process
        // guard reaches only the linked SDK, so inject the fixture certificate
        // into the DLL as well. The guard clears the roots when the run ends.
        let _dll_roots = match &args.dll {
            Some(dll) => install_direct_dll_trust(&_config, dll)?,
            None => None,
        };
        let mut backend = if let Some(dll) = &args.dll {
            DirectBackend::dll(dll)?
        } else {
            DirectBackend::library()
        };
        let report = replay::run(&fixture, &mut backend, &options);
        println!("\n### sidecar: {command}");
        report.print(args.summary);
        failed |= report.has_failures(args.strict);
    }
    finish(failed, args.strict)
}

/// The mock sidecar in `target\debug`, the default for `--scenario` replays.
fn default_mock_sidecar() -> Result<String, String> {
    let path = PathBuf::from("target").join("debug").join(format!(
        "flex-odbc-mock-sidecar{}",
        std::env::consts::EXE_SUFFIX
    ));
    if !path.is_file() {
        return Err(format!(
            "{} is missing; build the mock (cargo build -p flex-odbc-test-harness \
             --bin flex-odbc-mock-sidecar) or pass --sidecar",
            path.display()
        ));
    }
    Ok(format!("\"{}\"", path.display()))
}

fn list_scenarios(args: &ScenariosArgs) -> Result<(), String> {
    let scenarios = scenarios::load(&args.manifest)?;
    for scenario in &scenarios {
        println!("{}: {}", scenario.name, scenario.fixture.display());
    }
    Ok(())
}

fn default_sidecar() -> Result<String, String> {
    let path = flex_odbc_test_harness::target_dir()
        .join("debug")
        .join(format!("rust-sidecar{}", std::env::consts::EXE_SUFFIX));
    if !path.is_file() {
        return Err(format!(
            "{} is missing; build the Rust sample (cargo build -p flex-odbc-rust-sample) or pass --sidecar",
            path.display()
        ));
    }
    Ok(format!("\"{}\"", path.display()))
}

fn finish(failed: bool, strict: bool) -> Result<(), String> {
    if !failed {
        return Ok(());
    }
    if strict {
        Err("replay reported FAIL or DIFF (--strict)".to_owned())
    } else {
        Err("replay reported FAIL".to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_args(args: &[&str]) -> Result<Command, String> {
        parse(args.iter().map(|arg| (*arg).to_owned()))
    }

    fn temp_dir(name: &str) -> PathBuf {
        let directory = std::env::temp_dir().join(format!(
            "flex-odbc-client-simulator-cli-{name}-{}",
            std::process::id()
        ));
        drop(std::fs::remove_dir_all(&directory));
        std::fs::create_dir_all(&directory).expect("create temp dir");
        directory
    }

    fn scenario_manifest(directory: &Path) -> PathBuf {
        std::fs::write(directory.join("fixture.json"), "{}").expect("fixture");
        let manifest = directory.join("scenarios.json");
        std::fs::write(
            &manifest,
            r#"{"schemaVersion": 1, "scenarios": [
                {"name": "import", "fixture": "fixture.json"}
            ]}"#,
        )
        .expect("manifest");
        manifest
    }

    #[test]
    fn a_scenario_resolves_its_fixture_from_the_manifest() {
        let directory = temp_dir("scenario");
        let manifest = scenario_manifest(&directory);
        let manifest = manifest.to_str().expect("utf-8 path");
        let command = parse_args(&[
            "replay",
            "--scenario",
            "import",
            "--manifest",
            manifest,
            "--direct",
            "--library",
        ])
        .expect("scenario replay parses");
        match command {
            Command::Replay(args) => {
                assert_eq!(args.fixture, directory.join("fixture.json"));
                assert_eq!(args.scenario.as_deref(), Some("import"));
            }
            _ => panic!("expected a replay command"),
        }
    }

    #[test]
    fn fixture_and_scenario_are_mutually_exclusive() {
        let error = parse_args(&[
            "replay",
            "--fixture",
            "one.json",
            "--scenario",
            "import",
            "--direct",
            "--library",
        ])
        .err()
        .expect("both fixture selectors should fail");
        assert!(error.contains("exactly one"), "{error}");
    }

    #[test]
    fn replay_requires_a_fixture_selector() {
        let error = parse_args(&["replay", "--direct", "--library"])
            .err()
            .expect("no selector should fail");
        assert!(error.contains("--fixture or --scenario"), "{error}");
    }

    #[test]
    fn manifest_requires_a_scenario() {
        let error = parse_args(&[
            "replay",
            "--manifest",
            "scenarios.json",
            "--direct",
            "--library",
        ])
        .err()
        .expect("manifest alone should fail");
        assert!(error.contains("--manifest requires --scenario"), "{error}");
    }

    #[test]
    fn scenario_listing_uses_the_requested_manifest() {
        let directory = temp_dir("list");
        let manifest = scenario_manifest(&directory);
        let manifest = manifest.to_str().expect("utf-8 path");
        match parse_args(&["scenarios", "--manifest", manifest]).expect("list parses") {
            Command::Scenarios(args) => assert_eq!(args.manifest, PathBuf::from(manifest)),
            _ => panic!("expected a scenarios command"),
        }
    }

    #[test]
    fn unknown_scenario_names_fail_with_the_known_list() {
        let directory = temp_dir("unknown");
        let manifest = scenario_manifest(&directory);
        let error = parse_args(&[
            "replay",
            "--scenario",
            "missing",
            "--manifest",
            manifest.to_str().expect("utf-8 path"),
            "--direct",
            "--library",
        ])
        .err()
        .expect("unknown scenario should fail");
        assert!(error.contains("no scenario named 'missing'"), "{error}");
        assert!(error.contains("import"), "{error}");
    }

    #[test]
    fn the_sessions_option_names_the_table_select_heuristic_or_explicit_threads() {
        let command = parse_args(&[
            "extract",
            "--trace",
            "trace.log",
            "--out",
            "fixture.json",
            "--sessions",
            "last-table-selects",
        ])
        .expect("last-table-selects is accepted");
        match command {
            Command::Extract(args) => assert!(args.threads.is_empty()),
            _ => panic!("expected an extract command"),
        }

        let command = parse_args(&[
            "extract",
            "--trace",
            "trace.log",
            "--out",
            "fixture.json",
            "--sessions",
            "68dc-3d10, 1d78-701c,be4-1f34",
        ])
        .expect("explicit thread ids are accepted");
        match command {
            Command::Extract(args) => {
                assert_eq!(args.threads, vec!["68dc-3d10", "1d78-701c", "be4-1f34"])
            }
            _ => panic!("expected an extract command"),
        }

        let error = parse_args(&[
            "extract",
            "--trace",
            "trace.log",
            "--out",
            "fixture.json",
            "--sessions",
            ",",
        ])
        .err()
        .expect("an empty session list is rejected");
        assert!(error.contains("names no thread ids"), "{error}");
    }
}
