//! The sidecar target: the real host over TLS gRPC against an external
//! sidecar process (the Java/H2 sample is the reference target), driven
//! through the linked SDK or a built DLL.
//!
//! The tool spawns the `--sidecar` command with the fixture's TLS flags
//! appended and points the driver key at the child's endpoint. The child
//! inherits the process environment, so `FLEX_ODBC_SAMPLE_DATA` reaches a
//! sample backend that loads its CSV data from it.

pub mod workload;

use std::fs;
use std::path::PathBuf;

use flex_odbc::ipc::trust_roots::TrustRootsGuard;
use flex_odbc_test_support::{DllTrustRootsGuard, DriverConfigFixture, GrpcCommandServer};

use crate::cli::{Options, Target, TransportChoice};
use crate::dm;
use crate::machine;
use crate::mock::capture_panic;
use crate::mock::client;
use crate::mock::workload::connection_text;
use crate::report::{self, PhaseReport, PhaseSamples};

/// Every sidecar phase name, in report order.
pub const PHASES: [&str; 12] = [
    "sidecar.env.handshake",
    "sidecar.connect",
    "sidecar.prepare",
    "sidecar.execute",
    "sidecar.getdata.row",
    "sidecar.bindcol.row",
    "sidecar.catalog.tables",
    "sidecar.info.dbms",
    "sidecar.wide.exec_direct",
    "sidecar.wide.info",
    "sidecar.env.parallel",
    "sidecar.calibrate.cpu",
];

/// The phase that scales a comparison to the baseline's machine speed.
///
/// It runs fixed CPU work in the benchmark process with no driver call, so a
/// driver-wide slowdown raises every compared phase's ratio.
pub const CALIBRATOR: &str = "sidecar.calibrate.cpu";

/// The legacy calibrator phase, used when a baseline predates the host-side
/// calibration phase.
pub const LEGACY_CALIBRATOR: &str = "sidecar.env.parallel";

/// Run the sidecar target and return the process exit code.
#[allow(clippy::expect_used)]
// The CLI rejects `--dm` without `--dsn` before the target runs.
pub fn run(options: &Options) -> Result<u8, String> {
    let baseline = match &options.compare {
        Some(path) => Some(load_baseline(path)?),
        None => None,
    };
    let Some(transport_choice) = options.transport.as_ref() else {
        return Err("--target sidecar requires a transport".to_owned());
    };
    let Some(command) = options.sidecar_command.as_deref() else {
        return Err("--target sidecar requires --sidecar".to_owned());
    };

    // The trust seam names the registered driver DLL; a missing value is an
    // error before the sidecar child is spawned or a certificate is minted.
    let is_dm = matches!(transport_choice, TransportChoice::Dm);
    if is_dm {
        dm::require_environment_dll()?;
    }
    let connection_text = connection_text(transport_choice, options.dsn.as_deref());

    // The command server appends the TLS flags and waits for the child's
    // listening line; a spawn or startup failure is a runtime error.
    let server = GrpcCommandServer::start(command)?;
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

    let mock_mode = machine::mock_mode_for(Target::Sidecar, None);
    let mut machine_tag = machine::detect(
        options.iterations,
        options.warmup,
        options.scan_rows,
        options.environments,
        &mock_mode,
    );
    machine_tag.target = Some("sidecar".to_owned());
    machine_tag.transport = Some(transport_choice.name().to_owned());
    machine_tag.sidecar = Some(command.to_owned());
    let dm_env = std::env::var_os(dm::DLL_ENV).map(PathBuf::from);
    machine::apply_artifact_identity(
        &mut machine_tag,
        transport_choice,
        Some(command),
        dm_env.as_deref(),
    )?;
    if is_dm {
        machine_tag.dm_version = Some(dm::registry::dm_version());
        machine_tag.driver_registered = Some(dm::registry::driver_registered(
            options.dsn.as_deref().expect("--dm requires --dsn"),
        ));
    }

    // A failed ODBC call aborts the phase run as an error, not an unwind, so
    // the process exits 1 and the guards below still drop to reap the child.
    let samples = capture_panic(|| {
        workload::run(
            transport.as_ref(),
            &connection_text,
            options.iterations,
            options.warmup,
            options.environments,
        )
    })?;
    debug_assert_eq!(samples.len(), PHASES.len());
    for (phase, expected) in samples.iter().zip(PHASES) {
        debug_assert_eq!(phase.name, expected);
    }

    let phases: Vec<PhaseReport> = samples.iter().map(PhaseSamples::to_report).collect();
    let (phases, comparison, retry) = compare(
        &machine_tag,
        phases,
        baseline.as_ref(),
        transport.as_ref(),
        &connection_text,
        options,
    )?;

    let report = report::Report {
        schema: 1,
        mode: "sidecar".to_owned(),
        target: Some("sidecar".to_owned()),
        transport: Some(transport_choice.name().to_owned()),
        sidecar: Some(command.to_owned()),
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

/// The phases, optional comparison, and optional retry record after a run.
type Compared = (
    Vec<PhaseReport>,
    Option<report::Comparison>,
    Option<report::RetryReport>,
);

/// Compare the recorded phases against `baseline`, retrying regressed phases
/// alone on fresh connections; without a baseline there is no comparison.
fn compare(
    machine_tag: &machine::MachineTag,
    phases: Vec<PhaseReport>,
    baseline: Option<&report::Baseline>,
    transport: &dyn client::Transport,
    connection_text: &[u8],
    options: &Options,
) -> Result<Compared, String> {
    let Some(baseline) = baseline else {
        return Ok((phases, None, None));
    };
    let (phases, comparison, retry) = crate::retry::compare_with_retry(
        machine_tag,
        phases,
        baseline,
        &[CALIBRATOR, LEGACY_CALIBRATOR],
        |names| {
            capture_panic(|| {
                workload::rerun(
                    names,
                    transport,
                    connection_text,
                    options.iterations,
                    options.warmup,
                    options.environments,
                )
            })?
        },
        |_| std::thread::sleep(crate::retry::cooldown()),
        crate::retry::RETRY_BUDGET,
    )?;
    Ok((phases, Some(comparison), retry))
}

fn load_baseline(path: &PathBuf) -> Result<report::Baseline, String> {
    let text = fs::read_to_string(path)
        .map_err(|error| format!("failed to read baseline {}: {error}", path.display()))?;
    report::parse_baseline(&text)
        .map_err(|error| format!("invalid baseline {}: {error}", path.display()))
}

#[cfg(test)]
mod tests {
    #[test]
    fn sidecar_phase_table() {
        assert_eq!(crate::sidecar::PHASES.len(), 12);
        assert_eq!(crate::sidecar::CALIBRATOR, "sidecar.calibrate.cpu");
        assert_eq!(crate::sidecar::workload::PHASES.len(), 12);
        assert_eq!(
            crate::sidecar::PHASES,
            [
                "sidecar.env.handshake",
                "sidecar.connect",
                "sidecar.prepare",
                "sidecar.execute",
                "sidecar.getdata.row",
                "sidecar.bindcol.row",
                "sidecar.catalog.tables",
                "sidecar.info.dbms",
                "sidecar.wide.exec_direct",
                "sidecar.wide.info",
                "sidecar.env.parallel",
                "sidecar.calibrate.cpu",
            ]
        );
        let parallel = crate::sidecar::PHASES
            .iter()
            .position(|name| *name == "sidecar.env.parallel")
            .expect("sidecar.env.parallel is present");
        assert_eq!(
            crate::sidecar::PHASES[parallel + 1],
            "sidecar.calibrate.cpu"
        );
    }
}
