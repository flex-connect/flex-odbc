//! `flex-odbc-perf`: the flex-odbc performance benchmark.
//!
//! This task implements the `--local` mode: host-local timing over an
//! in-process mock setup driven through the real ANSI FFI entrypoints. The
//! library target exposes the internals so the integration tests can drive the
//! same setup in-process.

use std::ffi::OsString;
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;

mod cli;
mod local;
mod machine;
mod page;
pub mod report;

pub use cli::{Options, Parsed, parse_args};
pub use local::{DateStruct, Fixture, PHASES, TimeStruct, TimestampStruct};
pub use machine::MachineTag;

/// The usage line printed for `--help` and after a usage error.
pub const USAGE: &str = "usage: flex-odbc-perf --local [--iterations N] [--warmup N] \
[--out PATH] [--compare BASELINE] [--enforce]";

/// Run the benchmark with the process arguments (the first is the program).
pub fn run<I>(args: I) -> ExitCode
where
    I: IntoIterator<Item = OsString>,
{
    let parsed = match parse_args(args) {
        Ok(parsed) => parsed,
        Err(message) => {
            eprintln!("flex-odbc-perf: {message}");
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    let options = match parsed {
        Parsed::Help => {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Parsed::Run(options) => options,
    };
    match run_local(&options) {
        Ok(code) => ExitCode::from(code),
        Err(message) => {
            eprintln!("flex-odbc-perf: {message}");
            ExitCode::from(1)
        }
    }
}

fn run_local(options: &Options) -> Result<u8, String> {
    // A baseline is read and validated before any phase runs, so a bad
    // baseline never writes a report.
    let baseline = match &options.compare {
        Some(path) => Some(load_baseline(path)?),
        None => None,
    };

    let machine_tag = machine::detect();
    let fixture = Fixture::new();
    let phases: Vec<report::PhaseReport> = fixture
        .run_all(options.iterations, options.warmup)
        .iter()
        .map(report::PhaseSamples::to_report)
        .collect();
    let comparison = baseline
        .as_ref()
        .map(|baseline| report::compare(&machine_tag, &phases, baseline));

    let report = report::Report {
        schema: 1,
        mode: "local".to_owned(),
        generated_at: report::generated_at(),
        iterations: options.iterations,
        warmup: options.warmup,
        cargo_profile: machine::cargo_profile().to_owned(),
        machine_tag,
        phases,
        comparison,
    };

    summarize(&report);
    let mut text = serde_json::to_string_pretty(&report)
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
        Some(comparison) => report::enforced_exit(comparison, options.enforce),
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
            let regressed = comparison
                .phases
                .iter()
                .filter(|phase| phase.regressed)
                .count();
            eprintln!(
                "flex-odbc-perf: compared {} phases, {regressed} regressed (tolerance {}%)",
                comparison.phases.len(),
                comparison.tolerance_percent
            );
        } else {
            eprintln!("flex-odbc-perf: machine tag mismatch; comparison skipped");
        }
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
        ])
        .expect("parses") else {
            panic!("expected a run");
        };
        assert_eq!(options.iterations, 3);
        assert_eq!(options.warmup, 0);
        assert_eq!(options.out, Some(PathBuf::from("target/perf/x.json")));
        assert_eq!(options.compare, Some(PathBuf::from("baseline.json")));
        assert!(options.enforce);
    }
}
