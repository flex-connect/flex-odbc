use std::path::PathBuf;
use std::process::ExitCode;

use flex_odbc_test_harness::grpc_conformance::{self, SqlDialect};
use flex_odbc_test_harness::{
    DllTrustRootsGuard, DriverMode, configured_sidecar_commands, dm, target_dir,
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
    let mut case_names: Vec<String> = Vec::new();
    let mut sql_dialects: Vec<SqlDialect> = Vec::new();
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
            "--case" => {
                let name = args.next().ok_or("--case needs a case name")?;
                case_names.push(name);
            }
            "--sql-dialect" => {
                let value = args.next().ok_or_else(|| {
                    format!("--sql-dialect needs raw|normalized|absent\n\n{}", usage())
                })?;
                let dialect = SqlDialect::parse(&value).ok_or_else(|| {
                    format!(
                        "--sql-dialect must be raw, normalized, or absent, not '{value}'\n\n{}",
                        usage()
                    )
                })?;
                sql_dialects.push(dialect);
            }
            "-h" | "--help" => {
                print_usage();
                return Ok(true);
            }
            other => return Err(format!("unknown argument '{other}'\n\n{}", usage())),
        }
    }

    if !sql_dialects.is_empty() {
        let conflict = if explicit_sidecar {
            Some("--sidecar")
        } else if do_dm {
            Some("--dm")
        } else if do_replay {
            Some("--replay")
        } else if do_queries {
            Some("--queries")
        } else if do_parameters {
            Some("--parameters")
        } else if allow_unsupported {
            Some("--allow-unsupported")
        } else {
            None
        };
        if let Some(flag) = conflict {
            return Err(format!(
                "--sql-dialect cannot be combined with {flag}; it runs only its own dialect waves\n\n{}",
                usage()
            ));
        }
    }

    if !case_names.is_empty() && !do_queries {
        return Err(format!(
            "--case is valid only with --queries\n\n{}",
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

    if !sql_dialects.is_empty() {
        let mode = mode.unwrap_or_else(default_mode);
        return run_dialect_waves(&mode, &sql_dialects);
    }

    let mode = mode.unwrap_or_else(default_mode);
    println!("mode: {mode:?}");

    let commands = if commands.is_empty() {
        configured_sidecar_commands()
    } else {
        commands
    };
    if commands.is_empty() {
        return grpc_conformance::run_cli(
            &mode,
            do_replay,
            do_queries,
            do_parameters,
            allow_unsupported,
            &case_names,
        );
    }
    grpc_conformance::run_cli_sidecars(
        &mode,
        &commands,
        do_replay,
        do_queries,
        do_parameters,
        allow_unsupported,
        &case_names,
    )
}

/// Run each `--sql-dialect` wave in argument order and print its summary.
fn run_dialect_waves(mode: &DriverMode, dialects: &[SqlDialect]) -> Result<bool, String> {
    let mut passed = 0;
    let mut failed = 0;
    for dialect in dialects {
        match grpc_conformance::run_dialect_wave(mode, *dialect) {
            Ok(()) => {
                println!("PASS  dialect {}", dialect.as_str());
                passed += 1;
            }
            Err(reason) => {
                println!("FAIL  dialect {}\n      {reason}", dialect.as_str());
                failed += 1;
            }
        }
    }
    println!("      {passed} passed, {failed} failed");
    Ok(failed == 0)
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
       [--sidecar <command>]... [--allow-unsupported]
       [--replay] [--queries] [--parameters] [--case <name>]...
       [--sql-dialect <raw|normalized|absent>]...
       flex-odbc-test-harness --dm --dsn <name> [--dm-config-failure <missing|unusable>]
                              [--test-trust-dll <path> --test-trust-roots <pem>]

Runs the SDK conformance lifecycle (connect, reconnect, disconnect, SQLConnect,
non-ASCII, free) against each sidecar implementation. With --replay, runs the
captured function-baseline scenarios (the flex/portable subset that is not in
PENDING_REPLAY). With --queries, runs the execute/fetch/get-data query tier
against the captured query baselines. With --parameters, runs the bound-value
tier against the parameter fixture: it binds each case's values with
SQLBindParameter, executes, and compares the rows. The flags may be combined.
With --allow-unsupported, a function wave skips a scenario whose first failing
step is a declared unimplemented function that returned SQL_ERROR/HYC00 or
IM001; the declaration list comes from each sidecar's own hello reply, so the
flag is an error for a strict sidecar (the mock, the Java sample, and the
in-process CSV server) and inert without --replay. With --case, --queries runs
only the named query cases in fixture order; every name must match exactly.
With --sql-dialect (repeatable), runs only the requested dialect waves against
in-process stubs and no lifecycle or golden tier.
With --dm, runs the environment/connection lifecycle, the execute/fetch/get-data
query coverage, and the diagnostics and disconnect/cleanup coverage through the
Windows Driver Manager against an already-registered driver and DSN; it is
opt-in and not part of scripts/test.ps1. Without --dm, every tier runs over
TLS gRPC: without a sidecar command it runs the in-process CSV server, and
with one it starts each command once as a gRPC server.

  --library            Use the SDK library linked into this harness.
  --dll <path>         Load a built flex_odbc DLL (default: target/release/flex_odbc.dll
                       when present, otherwise --library).
  --replay             Replay the captured function baselines (see
                       test-harness/src/function_baseline_replay.rs for the policy and pending list).
  --queries            Run the query tier (query_cases() vs query-baselines.json).
  --parameters         Run the bound-value tier (parameter_cases() vs
                       parameter-baselines.json): bind every input parameter,
                       execute, fetch, and compare the rows.
  --case <name>        With --queries, run only the query case with this exact
                       name; repeat for several. Unknown names fail the run
                       before any tier runs. Filtered runs are bisection only.
  --sql-dialect <raw|normalized|absent>
                       Run one SQL dialect wave per occurrence, in argument
                       order, then exit. Each wave starts an in-process stub
                       gRPC server whose hello reply advertises the mode
                       (normalized: supports_normalized_sql true; raw: false
                       with no wire presence; absent: the proto3 default), executes
                       the frozen probe SELECT TOP 2 [a] FROM [t] through the
                       selected driver with SQLExecDirect, and asserts the wire
                       query equals the raw or normalized golden text. Prints
                       PASS/FAIL dialect <mode> per wave and a
                       '<n> passed, <m> failed' summary. Runs only these waves:
                       cannot be combined with --sidecar, --dm, --replay,
                       --queries, --parameters, or --allow-unsupported.
  --allow-unsupported  Skip a function-baseline scenario whose first failing step
                       is a function the sidecar declared unimplemented in its
                       hello reply and that returned HYC00/IM001. Legal only for
                       a starter sidecar; inert without --replay.
  --sidecar <command>  gRPC server command line; repeat for multiple
                       implementations. If omitted, reads newline-separated
                       commands from FLEX_ODBC_CONFORMANCE_SIDECARS. Without a
                       command, runs the in-process CSV server (one session per
                       channel). Each command is started once with freshly
                       minted PKI and a token, and the lifecycle, --replay,
                       --queries, and --parameters tiers run against it.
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
                       with --library, --dll, --replay, --queries,
                       --parameters, or --sidecar.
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
  flex-odbc-test-harness --library --queries
  flex-odbc-test-harness --dm --dsn \"flex-odbc Test\""
}

fn print_usage() {
    println!("{}", usage());
}
