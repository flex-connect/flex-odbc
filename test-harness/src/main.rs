use std::path::PathBuf;
use std::process::ExitCode;

#[cfg(feature = "grpc")]
use flex_odbc_test_harness::grpc_conformance;
use flex_odbc_test_harness::{
    DriverMode, SIDECAR_COMMANDS_ENV, SidecarConfig, configured_sidecar_commands, dm,
    function_baseline_replay, function_baselines, query_baseline_replay, query_baselines,
    run_commands, target_dir,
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
    let mut explicit_sidecar = false;
    let mut dsn: Option<String> = None;
    let mut do_dm = false;
    let mut dm_config_failure: Option<dm::ConfigFailureShape> = None;
    let mut do_grpc = false;
    let mut do_replay = false;
    let mut do_queries = false;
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
                explicit_sidecar = true;
            }
            "--dm" => do_dm = true,
            "--dm-config-failure" => {
                let value = args
                    .next()
                    .ok_or("--dm-config-failure needs missing|unusable")?;
                dm_config_failure =
                    Some(dm::ConfigFailureShape::parse(&value).ok_or_else(|| {
                        format!(
                            "--dm-config-failure needs missing|unusable, not '{value}'\n\n{}",
                            usage()
                        )
                    })?);
            }
            "--grpc" => do_grpc = true,
            "--dsn" => dsn = Some(args.next().ok_or("--dsn needs a name")?),
            "--replay" => do_replay = true,
            "--queries" => do_queries = true,
            "-h" | "--help" => {
                print_usage();
                return Ok(true);
            }
            other => return Err(format!("unknown argument '{other}'\n\n{}", usage())),
        }
    }

    if dm_config_failure.is_some() && !do_dm {
        return Err(format!("--dm-config-failure requires --dm\n\n{}", usage()));
    }

    if do_grpc {
        #[cfg(not(feature = "grpc"))]
        {
            return Err(format!(
                "--grpc requires a build with the `grpc` feature\n\n{}",
                usage()
            ));
        }
        #[cfg(feature = "grpc")]
        {
            if do_dm {
                return Err(format!(
                    "--grpc cannot be combined with --dm\n\n{}",
                    usage()
                ));
            }
            if dsn.is_some() {
                return Err(format!(
                    "--grpc cannot be combined with --dsn\n\n{}",
                    usage()
                ));
            }
            let Some(mode) = mode else {
                return Err(format!(
                    "--grpc needs --library or --dll <path>\n\n{}",
                    usage()
                ));
            };
            println!("mode: {mode:?}");
            let grpc_commands = if commands.is_empty() {
                configured_sidecar_commands()
            } else {
                commands
            };
            if grpc_commands.is_empty() {
                return grpc_conformance::run_cli(&mode, do_replay, do_queries);
            }
            return grpc_conformance::run_cli_sidecars(
                &mode,
                &grpc_commands,
                do_replay,
                do_queries,
            );
        }
    }

    if do_dm {
        if mode.is_some() {
            return Err(format!(
                "--dm cannot be combined with --library or --dll\n\n{}",
                usage()
            ));
        }
        if explicit_sidecar {
            return Err(format!(
                "--dm cannot be combined with --sidecar; the driver discovers its own sidecar\n\n{}",
                usage()
            ));
        }
        if do_replay {
            return Err(format!(
                "--dm cannot be combined with --replay\n\n{}",
                usage()
            ));
        }
        if do_queries {
            return Err(format!(
                "--dm cannot be combined with --queries\n\n{}",
                usage()
            ));
        }
        let Some(dsn) = dsn else {
            return Err(format!("--dm needs --dsn <name>\n\n{}", usage()));
        };
        return Ok(match dm_config_failure {
            Some(shape) => dm::run_config_failure(shape, &dsn).succeeded(),
            None => dm::run(&dsn).succeeded(),
        });
    }

    if dsn.is_some() {
        return Err(format!("--dsn is only valid with --dm\n\n{}", usage()));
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

    if do_replay || do_queries {
        let mut passed = true;
        if do_replay {
            passed &= run_replay(&mode, &commands)?;
        }
        if do_queries {
            passed &= run_queries(&mode, &commands)?;
        }
        return Ok(passed);
    }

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

/// Replay the captured function baselines against each sidecar.
fn run_replay(mode: &DriverMode, commands: &[String]) -> Result<bool, String> {
    let driver = mode
        .driver()
        .map_err(|error| format!("could not create the driver: {error}"))?;
    let document = function_baselines::load(&function_baselines::baselines_path())?;

    let mut all_passed = true;
    for command in commands {
        let _config = SidecarConfig::from_command(command);
        let summary = function_baseline_replay::replay_document(driver.as_ref(), &document);
        println!("replay against: {command}");
        for (name, reason) in &summary.pending {
            println!("PEND  {name}\n      {reason}");
        }
        for (name, error) in &summary.failed {
            println!("FAIL  {name}\n      {error}");
        }
        println!(
            "      {} passed, {} pending, {} failed",
            summary.passed.len(),
            summary.pending.len(),
            summary.failed.len()
        );
        all_passed &= summary.failed.is_empty();
    }
    Ok(all_passed)
}

/// Run the execute -> fetch -> get-data query tier against each sidecar.
fn run_queries(mode: &DriverMode, commands: &[String]) -> Result<bool, String> {
    let driver = mode
        .driver()
        .map_err(|error| format!("could not create the driver: {error}"))?;
    let cases = query_baselines::query_cases()?;

    let mut all_passed = true;
    for command in commands {
        let _config = SidecarConfig::from_command(command);
        println!("queries against: {command}");
        let outcomes = query_baseline_replay::run_query_cases(driver.as_ref(), &cases);
        let mut passed = 0;
        let mut failed = 0;
        for outcome in outcomes {
            match outcome.result {
                Ok(()) => {
                    println!("PASS  {}", outcome.name);
                    passed += 1;
                }
                Err(error) => {
                    println!("FAIL  {}\n      {error}", outcome.name);
                    failed += 1;
                }
            }
        }
        println!("      {passed} passed, {failed} failed");
        all_passed &= failed == 0;
    }
    Ok(all_passed)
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
    "Usage: flex-odbc-test-harness [--library | --dll <path>] [--replay] [--queries] [--sidecar <command>]...
       flex-odbc-test-harness [--library | --dll <path>] --grpc [--replay] [--queries] [--sidecar <command>]...
       flex-odbc-test-harness --dm --dsn <name> [--dm-config-failure <missing|unusable>]

Runs the SDK conformance lifecycle (connect, reconnect, disconnect, SQLConnect,
non-ASCII, free) against each sidecar implementation. With --replay, runs the
captured function-baseline scenarios (the flex/portable subset that is not in
PENDING_REPLAY). With --queries, runs the execute/fetch/get-data query tier
against the captured query baselines. Both flags may be combined. With --dm,
runs the environment/connection lifecycle, the execute/fetch/get-data query
coverage, and the diagnostics and disconnect/cleanup coverage through the
Windows Driver Manager against an already-registered driver and DSN; it is
opt-in and not part of scripts/test.ps1. With --grpc, runs the same lifecycle,
--replay, and --queries tiers against an in-process CSV server over the gRPC
transport instead of spawning sidecars.

  --library            Use the SDK library linked into this harness.
  --dll <path>         Load a built flex_odbc DLL (default: target/release/flex_odbc.dll
                       when present, otherwise --library).
  --replay             Replay the captured function baselines (see
                       test-harness/src/function_baseline_replay.rs for the policy and pending list).
  --queries            Run the query tier (query_cases() vs query-baselines.json).
  --sidecar <command>  Sidecar command line; repeat for multiple implementations.
                       If omitted, reads newline-separated commands from
                       FLEX_ODBC_CONFORMANCE_SIDECARS.
  --grpc               Run against a gRPC TLS server. Without --sidecar and
                       with no FLEX_ODBC_CONFORMANCE_SIDECARS commands, runs
                       the in-process CSV server (one session per channel).
                       With commands, starts each command once as a gRPC
                       server with freshly minted PKI and a token, and runs
                       the lifecycle, --replay, and --queries tiers against it.
                       Requires --library or --dll and a build with the `grpc`
                       feature; cannot be combined with --dm or --dsn.
  --dm                 Run the Driver Manager lifecycle through odbc32.dll:
                       allocate the environment, set SQL_ATTR_ODBC_VERSION,
                       allocate and connect the DBC with SQLConnectW, then run
                       the query cases (SQLExecDirect, result metadata,
                       SQLBindCol/SQLFetch/SQLGetData, NULL, and truncation),
                       diagnostics (SQLGetDiagRec/SQLGetDiagField record
                       walking, header and record fields, ANSI and wide, and
                       truncation), the disconnect/cleanup sequence (free ENV
                       with a live DBC, free DBC while connected, a second
                       disconnect), disconnect, and free. Prints PASS per
                       step, SKIP when the host or the registration is
                       unavailable, and FAIL otherwise. Cannot be combined
                       with --library, --dll, --replay, --queries, or
                       --sidecar.
  --dm-config-failure <missing|unusable>
                       With --dm and --dsn, observe the config-failure
                       diagnostic through the Driver Manager for one shape.
                       FLEX_ODBC_ODBCINST_ROOT must name the scratch tree the
                       script provisioned: 'missing' has no flex-odbc driver
                       subkey (host IM002) and 'unusable' has one with an
                       unsupported protocol.type (host IM001). Runs SQLConnectW
                       and SQLDriverConnectW, prints every DBC diagnostic
                       record and a SUMMARY line per case, and classifies the
                       chain pass-through or dm-substituted.
  --dsn <name>         Registered data source name for --dm; required with it.

Example:
  flex-odbc-test-harness --dll target/release/flex_odbc.dll --sidecar \"my-sidecar --flag\"
  flex-odbc-test-harness --library --grpc --queries
  flex-odbc-test-harness --dm --dsn \"flex-odbc Test\""
}

fn print_usage() {
    println!("{}", usage());
}
