//! Command-line parsing and mode dispatch.

use std::path::{Path, PathBuf};

use flex_odbc_test_harness::{DllTrustRootsGuard, SidecarConfig};

use crate::direct::DirectBackend;
use crate::dm::DmBackend;
use crate::fixture::{self, Fixture};
use crate::replay::{self, Options};
use crate::trace::Trace;

const USAGE: &str = "\
client-simulator — replay captured ODBC application traces against flex-odbc

Extract a compact fixture from a Windows Driver Manager trace:
  client-simulator extract --trace <SQL.LOG> [--thread <id>]... \
[--sessions last-import] [--application <name>] [--mode <name>] --out <fixture.json>

Replay directly against flex-odbc (no Driver Manager):
  client-simulator replay --fixture <fixture.json> \
(--direct --library | --direct --dll <dll>) [--sidecar <cmd>]... \
[--summary] [--strict] [--check-data]

Replay through the Windows Driver Manager (opt-in, needs a registered DSN):
  client-simulator replay --fixture <fixture.json> --dm --dsn <name> \
[--test-trust-dll <dll> --test-trust-roots <pem>] [--summary] [--strict] [--sample-sql]

With --dm, --test-trust-dll preloads the feature-enabled test DLL and
--test-trust-roots injects the minted server certificate PEM through the
ADR 0008 decision 11 seam; both are required together. Without them the driver
trusts the Windows system store.

Direct mode is hermetic. `--sidecar` defaults to the Rust sample sidecar in
`target\\debug`. DM mode skips with a clear message when the DSN is not
registered.";

/// One parsed command.
pub enum Command {
    Extract(ExtractArgs),
    Replay(ReplayArgs),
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

/// `replay` arguments.
pub struct ReplayArgs {
    pub fixture: PathBuf,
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
        Command::Extract(args) => extract(args),
        Command::Replay(args) => replay(args),
    }
}

fn parse(mut args: impl Iterator<Item = String>) -> Result<Command, String> {
    let Some(command) = args.next() else {
        return Ok(Command::Help);
    };
    match command.as_str() {
        "extract" => parse_extract(args),
        "replay" => parse_replay(args),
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
        && sessions != "last-import"
    {
        return Err(format!(
            "unsupported --sessions value '{sessions}'; only 'last-import' is implemented"
        ));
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

    let fixture = fixture.ok_or_else(|| format!("replay requires --fixture\n\n{USAGE}"))?;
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

/// Inject the minted server certificate into the DLL the Driver Manager loads.
fn install_test_trust(dll: &Path, roots: &Path) -> Result<DllTrustRootsGuard, String> {
    let pem = std::fs::read(roots)
        .map_err(|error| format!("could not read {}: {error}", roots.display()))?;
    DllTrustRootsGuard::install_for(dll, &pem)
}

fn value(args: &mut impl Iterator<Item = String>, flag: &str) -> Result<String, String> {
    args.next()
        .ok_or_else(|| format!("{flag} requires a value"))
}

fn extract(args: ExtractArgs) -> Result<(), String> {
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
        trace.select_import_sessions(&[])?
    } else {
        trace.select_import_sessions(&args.threads)?
    };
    let captured_with =
        fixture::captured_with(&trace, args.application.as_deref(), args.mode.as_deref());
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

fn replay(args: ReplayArgs) -> Result<(), String> {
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
        vec![default_sidecar()?]
    } else {
        args.sidecars.clone()
    };

    let mut failed = false;
    for command in &sidecars {
        // The config sets FLEX_ODBC_ODBCINST_ROOT/FLEX_ODBC_SAMPLE_DATA and is
        // dropped (clearing them) before the next sidecar starts.
        let _config = SidecarConfig::from_command(command);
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
