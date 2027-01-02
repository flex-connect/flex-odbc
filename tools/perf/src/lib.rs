//! `flex-odbc-perf`: the flex-odbc performance benchmark.
//!
//! `--local` times host-local mock work in-process; `--target mock` drives the
//! real host over TLS gRPC against the perf-owned `--serve` sidecar through
//! the linked SDK or a built DLL. The library target exposes the internals so
//! the integration tests can drive the same setup in-process.

use std::ffi::OsString;
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, ExitCode, Stdio};

mod cli;
mod dm;
mod local;
mod machine;
pub mod mock;
mod page;
pub mod report;
mod retry;
pub mod sidecar;

pub use cli::{Options, Parsed, Target, TransportChoice, parse_args};
pub use local::{DateStruct, Fixture, PHASES, TimeStruct, TimestampStruct};
pub use machine::MachineTag;

/// The usage line printed for `--help` and after a usage error. The hidden
/// `--serve` mode is deliberately absent.
pub const USAGE: &str = "usage: flex-odbc-perf --local [--iterations N] [--warmup N] \
[--out PATH] [--compare BASELINE] [--enforce] [--require-match]
       flex-odbc-perf --target mock (--library | --dll PATH | --dm --dsn NAME) \
[--iterations N] [--warmup N] [--out PATH] [--compare BASELINE] [--enforce] \
[--require-match] [--scan-rows N] [--environments N] [--skip-lob]
       flex-odbc-perf --target sidecar --sidecar \"<COMMAND>\" \
(--library | --dll PATH | --dm --dsn NAME) [--iterations N] [--warmup N] \
[--out PATH] [--compare BASELINE] [--enforce] [--require-match] [--environments N]";

/// Run the benchmark with the process arguments (the first is the program).
pub fn run<I>(args: I) -> ExitCode
where
    I: IntoIterator<Item = OsString>,
{
    let raw: Vec<OsString> = args.into_iter().collect();
    let parsed = match parse_args(raw.clone()) {
        Ok(parsed) => parsed,
        Err(message) => {
            eprintln!("flex-odbc-perf: {message}");
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    let is_child = is_warmup_child();
    if warmup_needed(&parsed, is_child)
        && !warmup_suppressed(std::env::var(NO_WARMUP_ENV).ok().as_deref())
    {
        let child_args = raw.get(1..).unwrap_or(&[]);
        if let Err(message) = run_warmup_child(child_args) {
            eprintln!("flex-odbc-perf: {message}");
            return ExitCode::from(1);
        }
    }
    let options = match parsed {
        Parsed::Help => {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Parsed::Serve(options) => {
            return match mock::server::serve(&options) {
                Ok(()) => ExitCode::SUCCESS,
                Err(message) => {
                    eprintln!("flex-odbc-perf: {message}");
                    ExitCode::from(1)
                }
            };
        }
        Parsed::Run(options) => options,
    };
    let outcome = match options.target {
        Target::Local => run_local(&options),
        Target::Mock => mock::run(&options),
        Target::Sidecar => sidecar::run(&options),
    };
    match outcome {
        Ok(code) => ExitCode::from(code),
        Err(message) => {
            eprintln!("flex-odbc-perf: {message}");
            ExitCode::from(1)
        }
    }
}

/// Test-only environment variable that suppresses the discarded warm-up child.
const NO_WARMUP_ENV: &str = "FLEX_ODBC_PERF_NO_WARMUP";

/// The environment variable marking a discarded warm-up child process.
fn warmup_child_env() -> (&'static str, &'static str) {
    ("FLEX_ODBC_PERF_WARMUP_CHILD", "1")
}

/// Whether the test-only `FLEX_ODBC_PERF_NO_WARMUP` value suppresses the
/// discarded warm-up child. Only `"1"` suppresses it; benchmark tests set it so
/// they skip the extra process, and a recorded run leaves it unset.
fn warmup_suppressed(value: Option<&str>) -> bool {
    value == Some("1")
}

fn is_warmup_child() -> bool {
    let (key, value) = warmup_child_env();
    std::env::var_os(key).is_some_and(|actual| actual.to_str() == Some(value))
}

/// Only a recorded benchmark run spawns a warm-up child; the child itself,
/// `--help`, and `--serve` never do.
fn warmup_needed(parsed: &Parsed, is_child: bool) -> bool {
    !is_child && matches!(parsed, Parsed::Run(_))
}

/// Strip the flags the warm-up child must not receive: `--out <path>`,
/// `--compare <path>`, `--enforce`, and `--require-match`. Every other flag
/// and value is preserved in order, so the warm-up child runs the same full
/// workload as the recorded run without writing a report or comparing against
/// a baseline.
///
/// Scanning skips the value of every value-taking flag, so a value that spells
/// a stripped flag (for example `--dll --out`) is preserved as a value.
fn warmup_args(args: &[OsString]) -> Vec<OsString> {
    let mut stripped = Vec::with_capacity(args.len());
    let mut index = 0;
    while index < args.len() {
        let flag = args[index].to_string_lossy();
        if matches!(flag.as_ref(), "--out" | "--compare") {
            index += 2;
            continue;
        }
        if matches!(flag.as_ref(), "--enforce" | "--require-match") {
            index += 1;
            continue;
        }
        stripped.push(args[index].clone());
        index += 1;
        if cli::flag_takes_value(flag.as_ref())
            && let Some(value) = args.get(index)
        {
            stripped.push(value.clone());
            index += 1;
        }
    }
    stripped
}

/// Run one discarded warm-up process, capturing its stderr so a failure
/// propagates the child's diagnostic.
fn run_warmup_child(args: &[OsString]) -> Result<(), String> {
    let exe = std::env::current_exe()
        .map_err(|error| format!("could not locate the benchmark binary: {error}"))?;
    let (key, value) = warmup_child_env();
    let output = Command::new(exe)
        .args(warmup_args(args))
        .env(key, value)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .output()
        .map_err(|error| format!("could not spawn the warm-up process run: {error}"))?;
    if output.status.success() {
        return Ok(());
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    let detail = stderr.trim();
    if detail.is_empty() {
        Err(format!(
            "the warm-up process run failed with {}",
            output.status
        ))
    } else {
        Err(format!("the warm-up process run failed: {detail}"))
    }
}

fn run_local(options: &Options) -> Result<u8, String> {
    // A baseline is read and validated before any phase runs, so a bad
    // baseline never writes a report.
    let baseline = match &options.compare {
        Some(path) => Some(load_baseline(path)?),
        None => None,
    };

    let mock_mode = machine::mock_mode_for(Target::Local, None);
    let machine_tag = machine::detect(
        options.iterations,
        options.warmup,
        options.scan_rows,
        options.environments,
        &mock_mode,
    );
    let fixture = Fixture::new();
    let phases: Vec<report::PhaseReport> = fixture
        .run_all(options.iterations, options.warmup)
        .iter()
        .map(report::PhaseSamples::to_report)
        .collect();
    let (phases, comparison, retry) = match &baseline {
        Some(baseline) => {
            let (phases, comparison, retry) = retry::compare_with_retry(
                &machine_tag,
                phases,
                baseline,
                &[],
                |names| fixture.rerun(names, options.iterations, options.warmup),
                |_| std::thread::sleep(retry::cooldown()),
                retry::RETRY_BUDGET,
            )?;
            (phases, Some(comparison), retry)
        }
        None => (phases, None, None),
    };

    let report = report::Report {
        schema: 1,
        mode: "local".to_owned(),
        target: None,
        transport: None,
        sidecar: None,
        generated_at: report::generated_at(),
        iterations: options.iterations,
        warmup: options.warmup,
        scan_rows: options.scan_rows,
        environments: options.environments,
        mock_mode,
        cargo_profile: machine::cargo_profile().to_owned(),
        machine_tag,
        phases,
        comparison,
        retry,
    };

    write_and_report(options, &report)
}

/// Serialize the report to `--out` or stdout and return the enforced exit code.
pub(crate) fn write_and_report(options: &Options, report: &report::Report) -> Result<u8, String> {
    summarize(report);
    let mut text = serde_json::to_string_pretty(report)
        .map_err(|error| format!("failed to serialize the report: {error}"))?;
    text.push('\n');

    match &options.out {
        Some(path) => {
            if let Some(parent) = path.parent()
                && !parent.as_os_str().is_empty()
            {
                fs::create_dir_all(parent)
                    .map_err(|error| format!("failed to create {}: {error}", parent.display()))?;
            }
            fs::write(path, text.as_bytes())
                .map_err(|error| format!("failed to write {}: {error}", path.display()))?;
        }
        None => {
            let mut stdout = std::io::stdout();
            stdout
                .write_all(text.as_bytes())
                .and_then(|()| stdout.flush())
                .map_err(|error| format!("failed to write the report: {error}"))?;
        }
    }

    Ok(match &report.comparison {
        Some(comparison) => {
            if options.require_match && !comparison.matched {
                match &options.compare {
                    Some(path) => eprintln!(
                        "flex-odbc-perf: {} does not match this machine's tag; refresh it for this runner",
                        path.display()
                    ),
                    None => eprintln!("flex-odbc-perf: the baseline does not match this machine"),
                }
            }
            report::enforced_exit(comparison, options.enforce, options.require_match)
        }
        None => 0,
    })
}

fn load_baseline(path: &PathBuf) -> Result<report::Baseline, String> {
    let text = fs::read_to_string(path)
        .map_err(|error| format!("failed to read baseline {}: {error}", path.display()))?;
    report::parse_baseline(&text)
        .map_err(|error| format!("invalid baseline {}: {error}", path.display()))
}

fn summarize(report: &report::Report) {
    eprintln!(
        "flex-odbc-perf: {} phases x {} iterations ({} warmup)",
        report.phases.len(),
        report.iterations,
        report.warmup
    );
    if let Some(comparison) = &report.comparison {
        if comparison.matched {
            let gated = comparison.phases.iter().filter(|phase| phase.gated).count();
            let regressed = comparison
                .phases
                .iter()
                .filter(|phase| phase.regressed)
                .count();
            eprintln!(
                "flex-odbc-perf: compared {} phases ({gated} gated), {regressed} regressed (tolerance {}%)",
                comparison.phases.len(),
                comparison.tolerance_percent
            );
        } else {
            eprintln!("flex-odbc-perf: machine tag mismatch; comparison skipped");
        }
    }
    if let Some(retry) = &report.retry {
        eprintln!(
            "flex-odbc-perf: retried {} phase(s) in {} attempt(s): {}",
            retry.phases.len(),
            retry.attempts,
            retry.phases.join(", ")
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Parsed, String> {
        let mut argv = vec![OsString::from("flex-odbc-perf")];
        argv.extend(args.iter().map(OsString::from));
        parse_args(argv)
    }

    #[test]
    fn parse_help() {
        assert!(matches!(parse(&["--help"]), Ok(Parsed::Help)));
        assert!(matches!(parse(&["-h"]), Ok(Parsed::Help)));
    }

    #[test]
    fn parse_defaults() {
        let Parsed::Run(options) = parse(&["--local"]).expect("parses") else {
            panic!("expected a run");
        };
        assert_eq!(options.iterations, 30);
        assert_eq!(options.warmup, 5);
        assert_eq!(options.out, None);
        assert_eq!(options.compare, None);
        assert!(!options.enforce);
        assert!(!options.require_match);
    }

    #[test]
    fn parse_values() {
        let Parsed::Run(options) = parse(&[
            "--local",
            "--iterations",
            "3",
            "--warmup",
            "0",
            "--out",
            "target/perf/x.json",
            "--compare",
            "baseline.json",
            "--enforce",
            "--require-match",
        ])
        .expect("parses") else {
            panic!("expected a run");
        };
        assert_eq!(options.iterations, 3);
        assert_eq!(options.warmup, 0);
        assert_eq!(options.out, Some(PathBuf::from("target/perf/x.json")));
        assert_eq!(options.compare, Some(PathBuf::from("baseline.json")));
        assert!(options.enforce);
        assert!(options.require_match);
    }

    #[test]
    fn parse_require_match_needs_compare() {
        for args in [
            vec!["--local", "--require-match"],
            vec!["--target", "mock", "--library", "--require-match"],
        ] {
            let error = parse(&args).expect_err("a usage error");
            assert!(
                error.contains("--require-match requires --compare"),
                "{error}"
            );
        }
        let error =
            parse(&["--local", "--require-match", "--require-match"]).expect_err("a usage error");
        assert!(
            error.contains("--require-match may appear only once"),
            "{error}"
        );
    }

    #[test]
    fn cli_value_flag_classification() {
        for flag in [
            "--target",
            "--sidecar",
            "--dll",
            "--dsn",
            "--iterations",
            "--warmup",
            "--scan-rows",
            "--environments",
            "--out",
            "--compare",
            "--tls-cert",
            "--tls-key",
            "--bind",
            "--token-file",
        ] {
            assert!(cli::flag_takes_value(flag), "{flag} takes a value");
        }
        for flag in [
            "--local",
            "--library",
            "--dm",
            "--enforce",
            "--require-match",
            "--skip-lob",
            "--serve",
            "--help",
            "-h",
        ] {
            assert!(!cli::flag_takes_value(flag), "{flag} takes no value");
        }
    }

    #[test]
    #[allow(clippy::too_many_lines)]
    fn warmup_argument_stripping() {
        let os = |args: &[&str]| -> Vec<OsString> { args.iter().map(OsString::from).collect() };
        assert_eq!(
            warmup_args(&os(&[
                "--target",
                "mock",
                "--library",
                "--iterations",
                "3",
                "--warmup",
                "2",
                "--out",
                "target/perf/out.json",
                "--compare",
                "target/perf/base.json",
                "--enforce",
                "--require-match",
                "--scan-rows",
                "250",
                "--environments",
                "4",
                "--skip-lob",
            ])),
            os(&[
                "--target",
                "mock",
                "--library",
                "--iterations",
                "3",
                "--warmup",
                "2",
                "--scan-rows",
                "250",
                "--environments",
                "4",
                "--skip-lob",
            ])
        );
        assert_eq!(
            warmup_args(&os(&[
                "--local",
                "--iterations",
                "30",
                "--warmup",
                "5",
                "--out",
                "x.json",
                "--enforce",
            ])),
            os(&["--local", "--iterations", "30", "--warmup", "5"])
        );
        assert_eq!(
            warmup_args(&os(&[
                "--target",
                "sidecar",
                "--dm",
                "--dsn",
                "bench",
                "--sidecar",
                "mock-sidecar.exe",
                "--iterations",
                "2",
                "--warmup",
                "1",
                "--environments",
                "2",
                "--out",
                "x.json",
                "--compare",
                "base.json",
                "--require-match",
            ])),
            os(&[
                "--target",
                "sidecar",
                "--dm",
                "--dsn",
                "bench",
                "--sidecar",
                "mock-sidecar.exe",
                "--iterations",
                "2",
                "--warmup",
                "1",
                "--environments",
                "2",
            ])
        );
        // --out and --compare at the end of the argument list are stripped
        // with their values.
        assert_eq!(
            warmup_args(&os(&["--local", "--out", "x.json"])),
            os(&["--local"])
        );
        assert_eq!(
            warmup_args(&os(&["--local", "--compare", "base.json"])),
            os(&["--local"])
        );
        // A value that spells a stripped flag is a value, not that flag.
        assert_eq!(
            warmup_args(&os(&[
                "--target",
                "mock",
                "--dll",
                "--out",
                "--iterations",
                "2",
                "--out",
                "x.json",
                "--compare",
                "base.json",
                "--enforce",
            ])),
            os(&["--target", "mock", "--dll", "--out", "--iterations", "2"])
        );
        assert_eq!(
            warmup_args(&os(&[
                "--target",
                "mock",
                "--dm",
                "--dsn",
                "--enforce",
                "--iterations",
                "1",
            ])),
            os(&[
                "--target",
                "mock",
                "--dm",
                "--dsn",
                "--enforce",
                "--iterations",
                "1",
            ])
        );
        assert_eq!(warmup_child_env(), ("FLEX_ODBC_PERF_WARMUP_CHILD", "1"));
        assert!(!warmup_suppressed(None));
        assert!(warmup_suppressed(Some("1")));
        assert!(!warmup_suppressed(Some("0")));
        assert!(!warmup_suppressed(Some("true")));

        let run = parse(&["--local"]).expect("a run parses");
        assert!(warmup_needed(&run, false));
        assert!(!warmup_needed(&run, true));
        let help = parse(&["--help"]).expect("help parses");
        assert!(!warmup_needed(&help, false));
        let serve = parse(&[
            "--serve",
            "--tls-cert",
            "cert.pem",
            "--tls-key",
            "key.pem",
            "--bind",
            "127.0.0.1:0",
            "--token-file",
            "token.txt",
        ])
        .expect("serve parses");
        assert!(!warmup_needed(&serve, false));
    }
}
