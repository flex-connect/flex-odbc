//! The mock target: the real host over TLS gRPC against the perf-owned
//! sidecar, driven through the linked SDK or a built DLL.
//!
//! The `--serve` sidecar reads `MOCK_SIDECAR_MODE` once: `ok` (default)
//! constructs each reply, `bench` clones a prebuilt result and first page per
//! session, and `bench-floor` answers query execution with an empty success.

pub mod client;
pub mod convert;
pub mod lob;
pub mod result;
pub mod scan;
pub mod server;
pub mod workload;

use std::fs;
use std::path::PathBuf;

use flex_odbc::ipc::trust_roots::TrustRootsGuard;
use flex_odbc_test_support::{DllTrustRootsGuard, DriverConfigFixture, GrpcCommandServer};

use crate::cli::{Options, Target, TransportChoice};
use crate::dm;
use crate::machine;
use crate::report::{self, PhaseReport, PhaseSamples};

/// Every mock phase name, in report order.
pub const PHASES: [&str; 28] = [
    "mock.env.handshake",
    "mock.connect",
    "mock.prepare",
    "mock.execute",
    "mock.execute.param",
    "mock.fetch.page",
    "mock.getdata.small",
    "mock.getdata.small.steady",
    "mock.bindcol.small",
    "mock.bindcol.small.steady",
    "mock.catalog.tables",
    "mock.catalog.tables1000",
    "mock.info.dbms",
    "mock.wide.exec_direct",
    "mock.wide.info",
    "mock.columns200.fetch",
    "mock.env.parallel",
    "mock.calibrate.cpu",
    "mock.convert.query",
    "mock.convert.page",
    "mock.scan.getdata.call",
    "mock.scan.getdata.page100",
    "mock.scan.bindcol.call",
    "mock.scan.bindcol.page100",
    "mock.block.fetch",
    "mock.block.fetch_scroll",
    "mock.lob.getdata.page",
    "mock.lob.getdata.call",
];

/// The phase that scales a comparison to the baseline's machine speed.
///
/// It runs fixed CPU work in the benchmark process with no driver call, so a
/// driver-wide slowdown raises every compared phase's ratio.
pub const CALIBRATOR: &str = "mock.calibrate.cpu";

/// The legacy calibrator phase, used when a baseline predates the host-side
/// calibration phase.
pub const LEGACY_CALIBRATOR: &str = "mock.env.parallel";

/// Run the mock target and return the process exit code.
#[allow(clippy::expect_used, clippy::too_many_lines)]
// The CLI rejects `--dm` without `--dsn` before the target runs.
pub fn run(options: &Options) -> Result<u8, String> {
    let baseline = match &options.compare {
        Some(path) => Some(load_baseline(path)?),
        None => None,
    };
    let Some(transport_choice) = options.transport.as_ref() else {
        return Err("--target mock requires a transport".to_owned());
    };

    // The trust seam names the registered driver DLL; a missing value is an
    // error before the sidecar child is spawned or a certificate is minted.
    let is_dm = matches!(transport_choice, TransportChoice::Dm);
    if is_dm {
        dm::require_environment_dll()?;
    }
    let connection_text = workload::connection_text(transport_choice, options.dsn.as_deref());

    let exe = std::env::current_exe()
        .map_err(|error| format!("could not locate the benchmark binary: {error}"))?;
    let command = format!("\"{}\" --serve", exe.display());
    let server = GrpcCommandServer::start_with_env(
        &command,
        &[(
            "MOCK_SIDECAR_SCAN_ROWS".to_owned(),
            options.scan_rows.to_string(),
        )],
    )?;
    let certificate = fs::read(server.ca_path()).map_err(|error| {
        format!(
            "could not read the fixture certificate {}: {error}",
            server.ca_path().display()
        )
    })?;

    // The trust seam is installed before the transport loads or the phases
    // run, so a DLL without it fails before any report is written.
    let mut linked_trust = None;
    let mut dll_trust = None;
    let transport: Box<dyn client::Transport> = match transport_choice {
        TransportChoice::Library => {
            linked_trust = Some(
                TrustRootsGuard::install(&certificate)
                    .map_err(|error| format!("could not install test trust roots: {error}"))?,
            );
            Box::new(client::Linked)
        }
        TransportChoice::Dll(path) => {
            dll_trust = Some(DllTrustRootsGuard::install_for(path, &certificate)?);
            Box::new(client::Dll::load(path)?)
        }
        TransportChoice::Dm => {
            dll_trust = Some(DllTrustRootsGuard::for_environment(&certificate)?);
            Box::new(dm::client::Dm::load()?)
        }
    };

    let fixture = DriverConfigFixture::new();
    fixture.set("ProtocolType", "protobuf");
    fixture.set("TransportEndpoint", &server.endpoint());
    fixture.set("TransportTlsServerName", "localhost");
    fixture.set(
        "TransportTokenFile",
        &server.token_path().display().to_string(),
    );

    let mock_mode = machine::mock_mode_for(
        Target::Mock,
        std::env::var("MOCK_SIDECAR_MODE").ok().as_deref(),
    );
    let mut machine_tag = machine::detect(
        options.iterations,
        options.warmup,
        options.scan_rows,
        options.environments,
        &mock_mode,
    );
    machine_tag.target = Some("mock".to_owned());
    machine_tag.transport = Some(transport_choice.name().to_owned());
    let dm_env = std::env::var_os(dm::DLL_ENV).map(PathBuf::from);
    machine::apply_artifact_identity(&mut machine_tag, transport_choice, None, dm_env.as_deref())?;
    if is_dm {
        machine_tag.dm_version = Some(dm::registry::dm_version());
        machine_tag.driver_registered = Some(dm::registry::driver_registered(
            options.dsn.as_deref().expect("--dm requires --dsn"),
        ));
    }

    // A failed ODBC call aborts the phase run as an error, not an unwind, so
    // the process exits 1 and the guards below still drop to reap the child.
    let samples = capture_panic(|| {
        let mut samples = workload::run(
            transport.as_ref(),
            &connection_text,
            options.scan_rows,
            options.iterations,
            options.warmup,
            options.environments,
        );
        samples.extend(convert::run(
            transport.as_ref(),
            &connection_text,
            options.iterations,
            options.warmup,
        ));
        samples.extend(scan::run(
            transport.as_ref(),
            &connection_text,
            options.scan_rows,
            options.iterations,
            options.warmup,
        ));
        if !options.skip_lob {
            samples.extend(lob::run(transport.as_ref(), &connection_text));
        }
        samples
    })?;
    let expected: &[&str] = if options.skip_lob {
        &PHASES[..PHASES.len() - lob::PHASES.len()]
    } else {
        &PHASES
    };
    debug_assert_eq!(samples.len(), expected.len());
    for (phase, expected) in samples.iter().zip(expected) {
        debug_assert_eq!(phase.name, *expected);
    }

    let phases: Vec<PhaseReport> = samples.iter().map(PhaseSamples::to_report).collect();
    let (phases, comparison, retry) = match &baseline {
        Some(baseline) => {
            let (phases, comparison, retry) = crate::retry::compare_with_retry(
                &machine_tag,
                phases,
                baseline,
                &[CALIBRATOR, LEGACY_CALIBRATOR],
                |names| {
                    capture_panic(|| {
                        rerun(
                            names,
                            transport.as_ref(),
                            &connection_text,
                            options.scan_rows,
                            options.iterations,
                            options.warmup,
                            options.environments,
                        )
                    })?
                },
                |_| std::thread::sleep(crate::retry::cooldown()),
                crate::retry::RETRY_BUDGET,
            )?;
            (phases, Some(comparison), retry)
        }
        None => (phases, None, None),
    };

    let report = report::Report {
        schema: 1,
        mode: "mock".to_owned(),
        target: Some("mock".to_owned()),
        transport: Some(transport_choice.name().to_owned()),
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

    drop(dll_trust);
    drop(linked_trust);
    drop(fixture);
    drop(server);

    crate::write_and_report(options, &report)
}

fn load_baseline(path: &PathBuf) -> Result<report::Baseline, String> {
    let text = fs::read_to_string(path)
        .map_err(|error| format!("failed to read baseline {}: {error}", path.display()))?;
    report::parse_baseline(&text)
        .map_err(|error| format!("invalid baseline {}: {error}", path.display()))
}

/// Re-run the named mock phases in the given order, each on a fresh
/// environment and connection, and return their fresh samples.
fn rerun(
    names: &[&str],
    transport: &dyn client::Transport,
    connection_text: &[u8],
    scan_rows: usize,
    iterations: usize,
    warmup: usize,
    environments: usize,
) -> Result<Vec<PhaseSamples>, String> {
    let mut phases = Vec::with_capacity(names.len());
    for &name in names {
        let phase = if name.starts_with("mock.convert.") {
            convert::rerun(&[name], transport, connection_text, iterations, warmup)?
        } else if name.starts_with("mock.scan.") || name.starts_with("mock.block.") {
            scan::rerun(
                &[name],
                transport,
                connection_text,
                scan_rows,
                iterations,
                warmup,
            )?
        } else if name.starts_with("mock.lob.") {
            lob::rerun(&[name], transport, connection_text)?
        } else {
            workload::rerun(
                &[name],
                transport,
                connection_text,
                scan_rows,
                iterations,
                warmup,
                environments,
            )?
        };
        phases.extend(phase);
    }
    Ok(phases)
}

/// Turn a panic from the phase run into an error message naming the failure.
pub(crate) fn capture_panic<T>(run: impl FnOnce() -> T) -> Result<T, String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(run))
        .map_err(|payload| panic_message(payload.as_ref()))
}

fn panic_message(payload: &(dyn std::any::Any + Send)) -> String {
    if let Some(message) = payload.downcast_ref::<String>() {
        message.clone()
    } else if let Some(message) = payload.downcast_ref::<&str>() {
        (*message).to_owned()
    } else {
        "a benchmark call failed".to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::capture_panic;

    #[test]
    fn capture_panic_keeps_the_failure_message() {
        let message =
            capture_panic(|| panic!("{}", String::from("SQLExecute did not return SQL_SUCCESS")))
                .expect_err("the panic becomes an error");
        assert_eq!(message, "SQLExecute did not return SQL_SUCCESS");
    }

    #[test]
    fn capture_panic_keeps_a_str_failure_message() {
        let message = capture_panic(|| panic!("SQLBindCol did not return SQL_SUCCESS"))
            .expect_err("the panic becomes an error");
        assert_eq!(message, "SQLBindCol did not return SQL_SUCCESS");
    }

    #[test]
    fn capture_panic_passes_through_success() {
        assert_eq!(capture_panic(|| 7), Ok(7));
    }

    #[test]
    fn mock_phase_table() {
        assert_eq!(crate::mock::PHASES.len(), 28);
        assert_eq!(crate::mock::CALIBRATOR, "mock.calibrate.cpu");
        assert_eq!(crate::mock::workload::PHASES.len(), 18);
        assert_eq!(crate::mock::convert::PHASES.len(), 2);
        assert_eq!(crate::mock::scan::PHASES.len(), 6);
        assert_eq!(crate::mock::lob::PHASES.len(), 2);
        assert_eq!(
            crate::mock::PHASES,
            [
                "mock.env.handshake",
                "mock.connect",
                "mock.prepare",
                "mock.execute",
                "mock.execute.param",
                "mock.fetch.page",
                "mock.getdata.small",
                "mock.getdata.small.steady",
                "mock.bindcol.small",
                "mock.bindcol.small.steady",
                "mock.catalog.tables",
                "mock.catalog.tables1000",
                "mock.info.dbms",
                "mock.wide.exec_direct",
                "mock.wide.info",
                "mock.columns200.fetch",
                "mock.env.parallel",
                "mock.calibrate.cpu",
                "mock.convert.query",
                "mock.convert.page",
                "mock.scan.getdata.call",
                "mock.scan.getdata.page100",
                "mock.scan.bindcol.call",
                "mock.scan.bindcol.page100",
                "mock.block.fetch",
                "mock.block.fetch_scroll",
                "mock.lob.getdata.page",
                "mock.lob.getdata.call",
            ]
        );
        let parallel = crate::mock::PHASES
            .iter()
            .position(|name| *name == "mock.env.parallel")
            .expect("mock.env.parallel is present");
        assert_eq!(crate::mock::PHASES[parallel + 1], "mock.calibrate.cpu");
        assert_eq!(
            &crate::mock::PHASES[26..],
            ["mock.lob.getdata.page", "mock.lob.getdata.call"]
        );
    }
}
