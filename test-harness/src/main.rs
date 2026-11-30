use std::path::PathBuf;
use std::process::ExitCode;

use flex_odbc_test_harness::{
    DriverMode, SIDECAR_COMMANDS_ENV, configured_sidecar_commands, run_commands, target_dir,
};

fn main() -> ExitCode {
    match run() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<bool, String> {
    let mut mode: Option<DriverMode> = None;
    let mut commands = Vec::new();
    let mut args = std::env::args().skip(1);

    while let Some(argument) = args.next() {
        match argument.as_str() {
            "--library" => mode = Some(DriverMode::Library),
            "--dll" => {
                let path = args.next().ok_or("--dll needs a path")?;
                mode = Some(DriverMode::Dll(PathBuf::from(path)));
            }
            "--sidecar" => {
                let command = args.next().ok_or("--sidecar needs a command line")?;
                commands.push(command);
            }
            "-h" | "--help" => {
                print_usage();
                return Ok(true);
            }
            other => return Err(format!("unknown argument '{other}'\n\n{}", usage())),
        }
    }

    if commands.is_empty() {
        commands = configured_sidecar_commands();
    }
    if commands.is_empty() {
        return Err(format!(
            "no sidecar commands; pass --sidecar or set {SIDECAR_COMMANDS_ENV}\n\n{}",
            usage()
        ));
    }

    let mode = mode.unwrap_or_else(default_mode);
    println!("mode: {mode:?}");

    let results = run_commands(&mode, &commands);
    let mut failures = 0;
    for (command, result) in results {
        match result {
            Ok(()) => println!("PASS  {command}"),
            Err(error) => {
                failures += 1;
                println!("FAIL  {command}\n      {error}");
            }
        }
    }

    if failures == 0 {
        println!("all {} sidecar(s) passed", commands.len());
        Ok(true)
    } else {
        println!("{failures} of {} sidecar(s) failed", commands.len());
        Ok(false)
    }
}

fn default_mode() -> DriverMode {
    if let Some(dll) = newest_driver_dll() {
        DriverMode::Dll(dll)
    } else {
        DriverMode::Library
    }
}

/// Find the most recently built driver DLL, including build-script output dirs.
fn newest_driver_dll() -> Option<PathBuf> {
    let target = target_dir();
    let name = format!("flex_odbc{}", std::env::consts::DLL_SUFFIX);
    let mut candidates = Vec::new();

    for profile in ["release", "debug"] {
        let direct = target.join(profile).join(&name);
        if direct.is_file() {
            candidates.push(direct);
        }

        let build = target.join(profile).join("build").join("flex-odbc");
        if let Ok(entries) = std::fs::read_dir(build) {
            for entry in entries.flatten() {
                let candidate = entry.path().join("out").join(&name);
                if candidate.is_file() {
                    candidates.push(candidate);
                }
            }
        }
    }

    candidates.into_iter().max_by_key(|path| {
        std::fs::metadata(path)
            .and_then(|metadata| metadata.modified())
            .ok()
    })
}

fn usage() -> &'static str {
    "Usage: flex-odbc-test-harness [--library | --dll <path>] [--sidecar <command>]...

Runs the SDK conformance lifecycle (connect, reconnect, disconnect, SQLConnect,
non-ASCII, free) against each sidecar implementation.

  --library            Use the SDK library linked into this harness.
  --dll <path>         Load a built flex_odbc DLL (default: target/release/flex_odbc.dll
                       when present, otherwise --library).
  --sidecar <command>  Sidecar command line; repeat for multiple implementations.
                       If omitted, reads newline-separated commands from
                       FLEX_ODBC_CONFORMANCE_SIDECARS.

Example:
  flex-odbc-test-harness --dll target/release/flex_odbc.dll --sidecar \"my-sidecar --flag\""
}

fn print_usage() {
    println!("{}", usage());
}
