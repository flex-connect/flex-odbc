#![allow(clippy::too_many_lines)]

use std::path::PathBuf;
use std::process::ExitCode;

use flex_odbc_test_harness::grpc_conformance;
use flex_odbc_test_harness::{
    ConnectionInputs, DllTrustRootsGuard, DriverMode, configured_sidecar_commands,
    connection_inputs_from_env, dm, parse_dsn_key, resolve_connections, target_dir,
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
    let mut test_trust_dll: Option<PathBuf> = None;
    let mut test_trust_roots: Option<PathBuf> = None;
    let mut do_replay = false;
    let mut do_queries = false;
    let mut do_parameters = false;
    let mut allow_unsupported = false;
    let mut strict_acceptance = false;
    let mut case_names: Vec<String> = Vec::new();
    let mut scenario_names: Vec<String> = Vec::new();
    let mut connection_string: Option<String> = None;
    let mut lifecycle_connection_string: Option<String> = None;
    let mut replay_connection_string: Option<String> = None;
    let mut queries_connection_string: Option<String> = None;
    let mut parameters_connection_string: Option<String> = None;
    let mut dsn_keys: Vec<(String, String)> = Vec::new();
    let mut user_dsn: Option<String> = None;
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
            "--dsn" => dsn = Some(args.next().ok_or("--dsn needs a name")?),
            "--test-trust-dll" => {
                test_trust_dll = Some(PathBuf::from(
                    args.next().ok_or("--test-trust-dll needs a path")?,
                ));
            }
            "--test-trust-roots" => {
                test_trust_roots = Some(PathBuf::from(
                    args.next().ok_or("--test-trust-roots needs a PEM path")?,
                ));
            }
            "--replay" => do_replay = true,
            "--queries" => do_queries = true,
            "--parameters" => do_parameters = true,
            "--allow-unsupported" => allow_unsupported = true,
            "--strict-acceptance" => strict_acceptance = true,
            "--case" => {
                let name = args.next().ok_or("--case needs a case name")?;
                case_names.push(name);
            }
            "--scenario" => {
                let name = args.next().ok_or("--scenario needs a scenario name")?;
                scenario_names.push(name);
            }
            "--connection-string" => {
                connection_string = Some(args.next().ok_or("--connection-string needs a value")?);
            }
            "--lifecycle-connection-string" => {
                lifecycle_connection_string = Some(
                    args.next()
                        .ok_or("--lifecycle-connection-string needs a value")?,
                );
            }
            "--replay-connection-string" => {
                replay_connection_string = Some(
                    args.next()
                        .ok_or("--replay-connection-string needs a value")?,
                );
            }
            "--queries-connection-string" => {
                queries_connection_string = Some(
                    args.next()
                        .ok_or("--queries-connection-string needs a value")?,
                );
            }
            "--parameters-connection-string" => {
                parameters_connection_string = Some(
                    args.next()
                        .ok_or("--parameters-connection-string needs a value")?,
                );
            }
            "--dsn-key" => {
                let value = args.next().ok_or("--dsn-key needs KEY=VALUE")?;
                dsn_keys.push(parse_dsn_key(&value)?);
            }
            "--user-dsn" => {
                user_dsn = Some(args.next().ok_or("--user-dsn needs a name")?);
            }
            "-h" | "--help" => {
                print_usage();
                return Ok(true);
            }
            other => return Err(format!("unknown argument '{other}'\n\n{}", usage())),
        }
    }

    // No tier flag selects the unified run: the lifecycle plus every tier.
    // The deprecated tier aliases still select exactly their own tier.
    let run_all = !do_replay && !do_queries && !do_parameters;
    let replay = do_replay || run_all;
    let queries = do_queries || run_all;
    let parameters = do_parameters || run_all;

    // Strict acceptance is the unified run only, with an explicit sidecar.
    // Every rejection precedes any server start.
    if strict_acceptance {
        for (selected, alias) in [
            (do_replay, "--replay"),
            (do_queries, "--queries"),
            (do_parameters, "--parameters"),
        ] {
            if selected {
                return Err(format!(
                    "--strict-acceptance is valid only for the unified run, not with {alias}\n\n{}",
                    usage()
                ));
            }
        }
        if !case_names.is_empty() {
            return Err(format!(
                "--strict-acceptance is valid only for the unified run, not with --case\n\n{}",
                usage()
            ));
        }
        if !scenario_names.is_empty() {
            return Err(format!(
                "--strict-acceptance is valid only for the unified run, not with --scenario\n\n{}",
                usage()
            ));
        }
        if allow_unsupported {
            return Err(format!(
                "--strict-acceptance is valid only for the unified run, not with --allow-unsupported\n\n{}",
                usage()
            ));
        }
        if do_dm {
            return Err(format!(
                "--strict-acceptance cannot be combined with --dm\n\n{}",
                usage()
            ));
        }
        if !explicit_sidecar {
            return Err(format!(
                "--strict-acceptance requires an explicit --sidecar; the in-process server and an environment-provided list are not acceptance\n\n{}",
                usage()
            ));
        }
    }

    if !case_names.is_empty() && !queries {
        return Err(format!(
            "--case requires a query-bearing run (the unified form or the query tier)\n\n{}",
            usage()
        ));
    }

    if !scenario_names.is_empty() && !replay {
        return Err(format!(
            "--scenario requires a replay-bearing run (the unified form or the replay tier)\n\n{}",
            usage()
        ));
    }

    if queries_connection_string.is_some() && !queries {
        return Err(format!(
            "--queries-connection-string requires a query-bearing run (the unified form or the query tier)\n\n{}",
            usage()
        ));
    }

    if parameters_connection_string.is_some() && !parameters {
        return Err(format!(
            "--parameters-connection-string requires a parameter-bearing run (the unified form or the parameter tier)\n\n{}",
            usage()
        ));
    }

    if replay_connection_string.is_some() && !replay {
        return Err(format!(
            "--replay-connection-string requires a replay-bearing run (the unified form or the replay tier)\n\n{}",
            usage()
        ));
    }

    if allow_unsupported && !replay {
        return Err(format!(
            "--allow-unsupported requires a replay-bearing run\n\n{}",
            usage()
        ));
    }

    if dm_config_failure.is_some() && !do_dm {
        return Err(format!("--dm-config-failure requires --dm\n\n{}", usage()));
    }

    if (test_trust_dll.is_some() || test_trust_roots.is_some()) && !do_dm {
        return Err(format!(
            "--test-trust-dll and --test-trust-roots require --dm\n\n{}",
            usage()
        ));
    }
    if test_trust_dll.is_some() != test_trust_roots.is_some() {
        return Err(format!(
            "--test-trust-dll and --test-trust-roots must be used together\n\n{}",
            usage()
        ));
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
        if do_parameters {
            return Err(format!(
                "--dm cannot be combined with --parameters\n\n{}",
                usage()
            ));
        }
        if !case_names.is_empty() {
            return Err(format!("--case is not valid with --dm\n\n{}", usage()));
        }
        if !scenario_names.is_empty() {
            return Err(format!("--scenario is not valid with --dm\n\n{}", usage()));
        }
        if allow_unsupported {
            return Err(format!(
                "--allow-unsupported is not valid with --dm\n\n{}",
                usage()
            ));
        }
        for (set, flag) in [
            (connection_string.is_some(), "--connection-string"),
            (
                lifecycle_connection_string.is_some(),
                "--lifecycle-connection-string",
            ),
            (
                replay_connection_string.is_some(),
                "--replay-connection-string",
            ),
            (
                queries_connection_string.is_some(),
                "--queries-connection-string",
            ),
            (
                parameters_connection_string.is_some(),
                "--parameters-connection-string",
            ),
            (!dsn_keys.is_empty(), "--dsn-key"),
            (user_dsn.is_some(), "--user-dsn"),
        ] {
            if set {
                return Err(format!("{flag} is not valid with --dm\n\n{}", usage()));
            }
        }
        let Some(dsn) = dsn else {
            return Err(format!("--dm needs --dsn <name>\n\n{}", usage()));
        };
        // The Driver Manager loads the registered DLL in this process, so
        // preloading the same path and injecting roots reaches the module the
        // DM calls. The guard clears the roots after the run.
        let _roots = match (test_trust_dll, test_trust_roots) {
            (Some(dll), Some(roots)) => Some(install_test_trust(&dll, &roots)?),
            _ => None,
        };
        return Ok(match dm_config_failure {
            Some(shape) => dm::run_config_failure(shape, &dsn).succeeded(),
            None => dm::run(&dsn).succeeded(),
        });
    }

    if dsn.is_some() {
        return Err(format!("--dsn is only valid with --dm\n\n{}", usage()));
    }

    let env_inputs = connection_inputs_from_env();
    let inputs = ConnectionInputs {
        base: connection_string.or(env_inputs.base),
        lifecycle: lifecycle_connection_string.or(env_inputs.lifecycle),
        replay: replay_connection_string.or(env_inputs.replay),
        queries: queries_connection_string.or(env_inputs.queries),
        parameters: parameters_connection_string.or(env_inputs.parameters),
        dsn_keys,
        user_dsn,
    };
    let resolved = resolve_connections(&inputs)?;

    let mode = mode.unwrap_or_else(default_mode);
    println!("mode: {mode:?}");

    let commands = if commands.is_empty() {
        configured_sidecar_commands()
    } else {
        commands
    };
    let selection = grpc_conformance::RunSelection {
        replay,
        queries,
        parameters,
        allow_unsupported,
        strict_acceptance,
        case_names: &case_names,
        scenario_names: &scenario_names,
        connections: &resolved.strings,
        user_dsn: resolved.user_dsn.as_ref(),
    };
    if commands.is_empty() {
        return grpc_conformance::run_cli(&mode, &selection);
    }
    grpc_conformance::run_cli_sidecars(&mode, &commands, &selection)
}

/// Inject the minted server certificate into the DLL the Driver Manager loads.
fn install_test_trust(
    dll: &std::path::Path,
    roots: &std::path::Path,
) -> Result<DllTrustRootsGuard, String> {
    let pem = std::fs::read(roots)
        .map_err(|error| format!("could not read {}: {error}", roots.display()))?;
    DllTrustRootsGuard::install_for(dll, &pem)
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
    "Usage: flex-odbc-test-harness [--library | --dll <path>]
       [--sidecar <command>]... [--allow-unsupported] [--strict-acceptance]
       [--case <name>]... [--scenario <name>]...
       flex-odbc-test-harness --dm --dsn <name> [--dm-config-failure <missing|unusable>]
                              [--test-trust-dll <path> --test-trust-roots <pem>]

With no tier flag, one run executes every tier in order: the SDK conformance
lifecycle (connect, reconnect, disconnect, SQLConnect, non-ASCII, free) as
step 0, the captured function-baseline replay (the flex/portable subset that
is not in PENDING_REPLAY), the execute/fetch/get-data query tier against the
captured query baselines, and the bound-value tier against the parameter
fixture (it binds each case's values with SQLBindParameter, executes, and
compares the rows). The deprecated single-tier aliases are still accepted but
hidden from this help; each selects exactly its own tier, and they may
combine. Every tier prints one stable `SUMMARY tier=<tier> ...` line.
With --allow-unsupported, the function wave skips a scenario whose first
failing step is a declared unimplemented function that returned
SQL_ERROR/HYC00 or IM001; the declaration list comes from each sidecar's own
hello reply, so the flag requires a replay-bearing run and is an error for a
strict sidecar (the mock, the Java sample, and the in-process CSV server).
With --case, the query tier runs only the named query cases in fixture order;
every name must match exactly. With --scenario, the function replay runs only
the named baseline scenarios in fixture order; every name must match exactly.
With --strict-acceptance, the unified run verifies the counts it derives from
the loaded fixtures (lifecycle passed; replay passed and pending equal to the
coverage, with zero failures and skips; every query and parameter case passed)
and requires an explicit --sidecar.
With --dm, runs the environment/connection lifecycle, the execute/fetch/get-data
query coverage, and the diagnostics and disconnect/cleanup coverage through the
Windows Driver Manager against an already-registered driver and DSN; it is
opt-in and not part of scripts/test.ps1. Without --dm, every tier runs over
TLS gRPC: without a sidecar command it runs the in-process CSV server, and
with one it starts each command once as a gRPC server.

  --library            Use the SDK library linked into this harness.
  --dll <path>         Load a built flex_odbc DLL (default: target/release/flex_odbc.dll
                       when present, otherwise --library).
  --case <name>        Run only the query case with this exact name; repeat for
                       several. Valid only for a query-bearing run. Unknown
                       names fail the run before any tier starts. Filtered runs
                       are bisection only.
  --scenario <name>    Run only the function-baseline scenario with this exact
                       name; repeat for several. Valid only for a replay-bearing
                       run. Unknown names fail the run before any server starts.
  --allow-unsupported  Skip a function-baseline scenario whose first failing step
                       is a function the sidecar declared unimplemented in its
                       hello reply and that returned HYC00/IM001. Legal only for
                       a starter sidecar and only for a replay-bearing run.
  --strict-acceptance  Accept the unified run only when its derived counts
                       match: the lifecycle passed, the function replay has zero
                       failures and skips with passed and pending equal to the
                       loaded coverage, and every query and parameter case
                       passed. Requires an explicit --sidecar; the in-process
                       server and an environment-provided list are not
                       acceptance. Rejected with a tier alias, --case,
                       --scenario, --allow-unsupported, or --dm.
  --sidecar <command>  gRPC server command line; repeat for multiple
                       implementations. If omitted, reads newline-separated
                       commands from FLEX_ODBC_CONFORMANCE_SIDECARS. Without a
                       command, runs the in-process CSV server (one session per
                       channel). Each command is started once with freshly
                       minted PKI and a token, and the lifecycle and every
                       selected tier run against it.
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
                       with --library, --dll, a tier selection, or --sidecar.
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
  --test-trust-dll <path>
  --test-trust-roots <pem>
                       With --dm, preload the feature-enabled test DLL and
                       inject the server certificate PEM through the ADR 0008
                       decision 11 seam. The Driver Manager loads that same
                       module in this process. Both flags are required
                       together; without them the driver trusts the Windows
                       system store.

Example:
  flex-odbc-test-harness --dll target/release/flex_odbc.dll --sidecar \"my-sidecar\"
  flex-odbc-test-harness --library --case customer_types
  flex-odbc-test-harness --dm --dsn \"flex-odbc Test\""
}

fn print_usage() {
    println!("{}", usage());
}
