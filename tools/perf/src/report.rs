//! The JSON report schema, metrics, comparison, and enforcement.

use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::machine::MachineTag;

/// The top-level report written by `--local` or `--target mock`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Report {
    pub schema: u32,
    pub mode: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transport: Option<String>,
    /// The exact `--sidecar` command line, present only for a sidecar run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sidecar: Option<String>,
    pub generated_at: String,
    pub iterations: usize,
    pub warmup: usize,
    pub scan_rows: usize,
    pub environments: usize,
    pub mock_mode: String,
    pub cargo_profile: String,
    pub machine_tag: MachineTag,
    pub phases: Vec<PhaseReport>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comparison: Option<Comparison>,
}

/// One phase's measured metrics.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PhaseReport {
    pub name: String,
    pub samples: usize,
    pub p50_ns: f64,
    pub p95_ns: f64,
    pub p99_ns: f64,
    pub throughput_per_sec: f64,
}

/// The comparison against a baseline with a matching machine tag.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Comparison {
    pub matched: bool,
    pub tolerance_percent: f64,
    /// The phase that scales the run to the baseline's machine speed. Absent
    /// for an absolute comparison.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub calibrator: Option<String>,
    /// The run's calibrator p95 over the baseline's; `1.0` when absolute.
    #[serde(default = "default_scale")]
    pub scale: f64,
    pub phases: Vec<ComparisonPhase>,
}

fn default_scale() -> f64 {
    1.0
}

/// One compared phase.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ComparisonPhase {
    pub name: String,
    pub baseline_p95_ns: f64,
    pub current_p95_ns: f64,
    pub delta_percent: f64,
    pub tolerance_percent: f64,
    /// Whether this phase's p95 is large enough to gate on. A phase below
    /// [`GATE_FLOOR_NS`] is compared and reported but never regresses.
    #[serde(default = "default_gated")]
    pub gated: bool,
    pub regressed: bool,
}

/// The smallest baseline p95, in nanoseconds, that gates.
///
/// A sub-100 µs phase's p95 is dominated by timer granularity and syscall
/// jitter rather than by driver work, so it is reported and never gates. The
/// Driver Manager nightly baselines gate the phases at and above this floor.
pub const GATE_FLOOR_NS: f64 = 100_000.0;

fn default_gated() -> bool {
    true
}

/// Raw samples for one phase, in iteration order.
#[derive(Debug, Clone)]
pub struct PhaseSamples {
    pub name: &'static str,
    pub samples: Vec<u64>,
}

impl PhaseSamples {
    /// Compute the report metrics with the nearest-rank percentile method.
    pub fn to_report(&self) -> PhaseReport {
        let (p50, p95, p99) = percentiles(&self.samples);
        PhaseReport {
            name: self.name.to_owned(),
            samples: self.samples.len(),
            p50_ns: p50,
            p95_ns: p95,
            p99_ns: p99,
            throughput_per_sec: if p50 <= 0.0 {
                0.0
            } else {
                1_000_000_000.0 / p50
            },
        }
    }
}

/// The nearest-rank p50/p95/p99 of the samples as `f64` nanoseconds.
///
/// `p = sorted[ceil(p * n) - 1]`, 1-based, clamped to `n - 1`, with no
/// interpolation. The input need not be sorted; an empty slice yields zeroes.
pub fn percentiles(samples: &[u64]) -> (f64, f64, f64) {
    if samples.is_empty() {
        return (0.0, 0.0, 0.0);
    }
    let mut sorted = samples.to_vec();
    sorted.sort_unstable();
    (
        nearest_rank(&sorted, 0.50),
        nearest_rank(&sorted, 0.95),
        nearest_rank(&sorted, 0.99),
    )
}

fn nearest_rank(sorted: &[u64], p: f64) -> f64 {
    let n = sorted.len();
    let rank = (p * n as f64).ceil() as usize;
    let index = rank.saturating_sub(1).min(n - 1);
    sorted[index] as f64
}

/// Format the current UTC instant as an RFC3339 string ending in `Z`.
pub fn generated_at() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or(0);
    format_rfc3339(seconds)
}

fn format_rfc3339(epoch_seconds: u64) -> String {
    let days = (epoch_seconds / 86_400) as i64;
    let remainder = epoch_seconds % 86_400;
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        remainder / 3_600,
        (remainder % 3_600) / 60,
        remainder % 60
    )
}

/// Convert a day count since 1970-01-01 to a proleptic Gregorian date.
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let day_of_era = (z - era * 146_097) as u64;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era as i64 + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = (day_of_year - (153 * month_prime + 2) / 5 + 1) as u32;
    let month = if month_prime < 10 {
        month_prime + 3
    } else {
        month_prime - 9
    } as u32;
    (if month <= 2 { year + 1 } else { year }, month, day)
}

/// A validated comparison baseline.
#[derive(Debug, Clone)]
pub struct Baseline {
    pub tolerance_percent: f64,
    pub machine_tag: serde_json::Map<String, Value>,
    pub phases: Vec<BaselinePhase>,
}

/// One phase carried by a baseline report.
#[derive(Debug, Clone)]
pub struct BaselinePhase {
    pub name: String,
    pub p95_ns: f64,
    /// A per-phase tolerance override; `None` uses the baseline top-level
    /// tolerance.
    pub tolerance_percent: Option<f64>,
}

#[derive(Deserialize)]
struct BaselineRaw {
    schema: u32,
    mode: String,
    machine_tag: serde_json::Map<String, Value>,
    phases: Vec<BaselinePhaseRaw>,
    #[serde(default = "default_tolerance")]
    tolerance_percent: f64,
}

#[derive(Deserialize)]
struct BaselinePhaseRaw {
    name: String,
    p95_ns: f64,
    #[serde(default)]
    tolerance_percent: Option<f64>,
}

fn default_tolerance() -> f64 {
    200.0
}

/// Parse and validate a baseline report. A malformed baseline is a runtime
/// failure (`exit 1`), never a gate failure.
pub fn parse_baseline(text: &str) -> Result<Baseline, String> {
    let raw: BaselineRaw = serde_json::from_str(text)
        .map_err(|error| format!("malformed baseline report: {error}"))?;
    if raw.schema != 1 {
        return Err(format!(
            "unsupported baseline schema {}: expected 1",
            raw.schema
        ));
    }
    let _ = raw.mode;
    Ok(Baseline {
        tolerance_percent: raw.tolerance_percent,
        machine_tag: raw.machine_tag,
        phases: raw
            .phases
            .into_iter()
            .map(|phase| BaselinePhase {
                name: phase.name,
                p95_ns: phase.p95_ns,
                tolerance_percent: phase.tolerance_percent,
            })
            .collect(),
    })
}

/// The tag keys a normalized comparison records but never matches.
///
/// The artifact digests (`dll_sha256`, `jar_sha256`) are recorded for
/// provenance only: a comparison normalized by the target's calibrator phase
/// already accounts for machine speed and is not tied to one artifact build,
/// so every runner and build compares against the same baseline. A normalized
/// comparison ignores these keys entirely (value, presence, and absence). An
/// absolute comparison (no calibrator) requires every key in this set to be
/// present and equal on both sides.
const NORMALIZED_UNMATCHED_TAG_KEYS: [&str; 2] = ["dll_sha256", "jar_sha256"];

/// The tag keys every comparison records but never matches.
///
/// `commit` is the git HEAD of the run, which changes on every push, so a
/// checked-in baseline can never match it. `cpu` is the runner's CPU model:
/// the hosted `windows-latest` pool mixes models within the same OS build,
/// core count, RAM, and rustc (ADR 0016 decision 9), so an absolute local
/// comparison cannot pin it either. Both absolute and normalized comparisons
/// ignore these keys entirely (value, presence, and absence).
const ALWAYS_UNMATCHED_TAG_KEYS: [&str; 2] = ["commit", "cpu"];

/// Compare the current run against a validated baseline.
///
/// `matched` is true only on symmetric tag equality: every key on either side
/// must be present and equal on both sides, except that the
/// [`ALWAYS_UNMATCHED_TAG_KEYS`] (`commit` and `cpu`) are ignored entirely
/// (value, presence, and absence) in every comparison, and the
/// [`NORMALIZED_UNMATCHED_TAG_KEYS`] (`dll_sha256` and `jar_sha256`) are
/// ignored entirely when the comparison is normalized. An absolute comparison
/// requires every key other than `commit` and `cpu`, including the artifact
/// digests. A mismatch produces no phase entries and never gates;
/// `calibrator` is then the first candidate (absent when the preference list is
/// empty).
///
/// `calibrators` is the preference list of calibrator phase names. The first
/// name present in both the run and the baseline is chosen and recorded as
/// `calibrator`; each compared phase's p95 is divided by the run's
/// machine-speed scale (the run's calibrator p95 over the baseline's), so a
/// slower or faster runner does not read as a regression. The chosen
/// calibrator phase itself is the scale and is not compared, and the artifact
/// digests join the [`NORMALIZED_UNMATCHED_TAG_KEYS`] set because they are
/// provenance only. An empty preference list is an absolute comparison: no
/// calibrator, a scale of `1.0`, and every key other than `commit` and `cpu`,
/// including the artifact digests, must be present and equal on both sides.
/// Every phase on either side,
/// other than the chosen calibrator, must be present on both sides; a phase
/// missing from either side is a runtime error. When no candidate is present
/// in both sides it is a runtime failure naming the side lacking one.
pub fn compare(
    current: &MachineTag,
    phases: &[PhaseReport],
    baseline: &Baseline,
    calibrators: &[&str],
) -> Result<Comparison, String> {
    let normalized = !calibrators.is_empty();
    if !tag_matches(current, baseline, normalized) {
        return Ok(Comparison {
            matched: false,
            tolerance_percent: baseline.tolerance_percent,
            calibrator: calibrators.first().map(|name| (*name).to_owned()),
            scale: 1.0,
            phases: Vec::new(),
        });
    }

    let calibrator = if calibrators.is_empty() {
        None
    } else {
        Some(select_calibrator(phases, baseline, calibrators)?)
    };

    let scale = match calibrator {
        Some(name) => {
            let baseline_phase = baseline
                .phases
                .iter()
                .find(|phase| phase.name == name)
                .ok_or_else(|| format!("the baseline has no {name} phase to calibrate against"))?;
            let current_phase = phases
                .iter()
                .find(|phase| phase.name == name)
                .ok_or_else(|| format!("the run has no {name} phase to calibrate against"))?;
            if baseline_phase.p95_ns <= 0.0 || current_phase.p95_ns <= 0.0 {
                1.0
            } else {
                current_phase.p95_ns / baseline_phase.p95_ns
            }
        }
        None => 1.0,
    };

    // Every current phase except the calibrator must have a baseline entry,
    // and every baseline phase except the calibrator must have a current
    // entry; a missing phase is a runtime failure, never a silent skip.
    for phase in phases
        .iter()
        .filter(|phase| Some(phase.name.as_str()) != calibrator)
    {
        if !baseline
            .phases
            .iter()
            .any(|candidate| candidate.name == phase.name)
        {
            return Err(format!("missing phase {} from the baseline", phase.name));
        }
    }
    for baseline_phase in baseline
        .phases
        .iter()
        .filter(|phase| Some(phase.name.as_str()) != calibrator)
    {
        if !phases.iter().any(|phase| phase.name == baseline_phase.name) {
            return Err(format!(
                "missing phase {} from the run",
                baseline_phase.name
            ));
        }
    }

    let mut compared = Vec::new();
    for phase in phases
        .iter()
        .filter(|phase| Some(phase.name.as_str()) != calibrator)
    {
        let baseline_phase = baseline
            .phases
            .iter()
            .find(|candidate| candidate.name == phase.name)
            .ok_or_else(|| format!("missing phase {} from the baseline", phase.name))?;
        let delta_percent = if baseline_phase.p95_ns <= 0.0 {
            0.0
        } else {
            100.0 * (phase.p95_ns / scale - baseline_phase.p95_ns) / baseline_phase.p95_ns
        };
        let gated = baseline_phase.p95_ns >= GATE_FLOOR_NS;
        let tolerance_percent = baseline_phase
            .tolerance_percent
            .unwrap_or(baseline.tolerance_percent);
        compared.push(ComparisonPhase {
            name: phase.name.clone(),
            baseline_p95_ns: baseline_phase.p95_ns,
            current_p95_ns: phase.p95_ns,
            delta_percent,
            tolerance_percent,
            gated,
            regressed: gated && delta_percent > tolerance_percent,
        });
    }

    Ok(Comparison {
        matched: true,
        tolerance_percent: baseline.tolerance_percent,
        calibrator: calibrator.map(str::to_owned),
        scale,
        phases: compared,
    })
}

/// Pick the first calibrator candidate present in both the run and the
/// baseline, or describe which side lacks one.
fn select_calibrator<'a>(
    phases: &[PhaseReport],
    baseline: &Baseline,
    calibrators: &[&'a str],
) -> Result<&'a str, String> {
    let in_run = |name: &str| phases.iter().any(|phase| phase.name == name);
    let in_baseline = |name: &str| baseline.phases.iter().any(|phase| phase.name == name);
    if let Some(name) = calibrators
        .iter()
        .copied()
        .find(|name| in_run(name) && in_baseline(name))
    {
        return Ok(name);
    }
    let tried = calibrators.join(", ");
    let run_has: Vec<&str> = calibrators
        .iter()
        .copied()
        .filter(|name| in_run(name))
        .collect();
    let baseline_has: Vec<&str> = calibrators
        .iter()
        .copied()
        .filter(|name| in_baseline(name))
        .collect();
    Err(match (run_has.is_empty(), baseline_has.is_empty()) {
        (true, true) => {
            format!("neither the run nor the baseline has a calibrator phase (tried {tried})")
        }
        (true, false) => format!("the run has no calibrator phase (tried {tried})"),
        (false, true) => format!("the baseline has no calibrator phase (tried {tried})"),
        (false, false) => format!(
            "the run has {} and the baseline has {}; no common calibrator phase",
            run_has.join(", "),
            baseline_has.join(", ")
        ),
    })
}

/// Whether the current tag map and the baseline tag map match symmetrically.
///
/// Every comparison ignores each [`ALWAYS_UNMATCHED_TAG_KEYS`] entry (`commit`
/// and `cpu`) entirely (value, presence, and absence). Normalized comparisons
/// also ignore each [`NORMALIZED_UNMATCHED_TAG_KEYS`] entry (`dll_sha256`,
/// `jar_sha256`); absolute comparisons require every other key on either side
/// to be present and equal.
fn tag_maps_match(
    current: &serde_json::Map<String, Value>,
    baseline: &serde_json::Map<String, Value>,
    normalized: bool,
) -> bool {
    // Symmetric equality: every key on either side must be present and equal
    // on both sides, except the always-unmatched keys and, when normalized,
    // the normalized-unmatched keys.
    current.keys().chain(baseline.keys()).all(|key| {
        if ALWAYS_UNMATCHED_TAG_KEYS.contains(&key.as_str())
            || (normalized && NORMALIZED_UNMATCHED_TAG_KEYS.contains(&key.as_str()))
        {
            return true;
        }
        match (current.get(key), baseline.get(key)) {
            (Some(actual), Some(expected)) => actual == expected,
            _ => false,
        }
    })
}

/// Whether the current machine tag matches the baseline's machine tag.
///
/// Every comparison ignores [`ALWAYS_UNMATCHED_TAG_KEYS`] (`commit` and `cpu`)
/// entirely; normalized comparisons also ignore [`NORMALIZED_UNMATCHED_TAG_KEYS`]
/// (`dll_sha256`, `jar_sha256`); absolute comparisons require every other key
/// on either side to be present and equal.
fn tag_matches(current: &MachineTag, baseline: &Baseline, normalized: bool) -> bool {
    let Ok(current_tag) = serde_json::to_value(current) else {
        return false;
    };
    let Some(current_tag) = current_tag.as_object() else {
        return false;
    };
    tag_maps_match(current_tag, &baseline.machine_tag, normalized)
}

/// The enforced exit code: `4` when `--require-match` sees a machine-tag
/// mismatch, `3` when `--enforce` sees a regression, otherwise `0`.
///
/// A mismatch outranks a regression: the phases were never compared, so there
/// is no regression verdict to report. Without `--require-match` a mismatch
/// stays a report, as ADR 0016 §4 defines it.
pub fn enforced_exit(comparison: &Comparison, enforce: bool, require_match: bool) -> u8 {
    if require_match && !comparison.matched {
        return 4;
    }
    if enforce && comparison.phases.iter().any(|phase| phase.regressed) {
        3
    } else {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::machine::cargo_profile;

    fn sample_report() -> Report {
        let phases = [PhaseSamples {
            name: "local.getdata.char",
            samples: (1..=30).collect(),
        }]
        .iter()
        .map(PhaseSamples::to_report)
        .collect();
        Report {
            schema: 1,
            mode: "local".to_owned(),
            target: None,
            transport: None,
            sidecar: None,
            generated_at: generated_at(),
            iterations: 30,
            warmup: 5,
            scan_rows: 1_000_000,
            environments: 4,
            mock_mode: "none".to_owned(),
            cargo_profile: cargo_profile().to_owned(),
            machine_tag: tag(),
            phases,
            comparison: None,
        }
    }

    fn tag() -> MachineTag {
        MachineTag {
            os: "windows".to_owned(),
            os_build: "22631".to_owned(),
            arch: "x86_64".to_owned(),
            cpu: "cpu".to_owned(),
            logical_cores: 20,
            ram_bytes: 1,
            rustc: "rustc test".to_owned(),
            cargo_profile: "debug".to_owned(),
            iterations: 30,
            warmup: 5,
            scan_rows: 1_000_000,
            environments: 4,
            mock_mode: "none".to_owned(),
            commit: "0123456789abcdef0123456789abcdef01234567".to_owned(),
            dm_version: None,
            driver_registered: None,
            target: None,
            transport: None,
            sidecar: None,
            dll_sha256: None,
            jar_sha256: None,
        }
    }

    fn compare_absolute(
        current: &MachineTag,
        phases: &[PhaseReport],
        baseline: &Baseline,
    ) -> Comparison {
        compare(current, phases, baseline, &[]).expect("an absolute comparison")
    }

    fn phase(name: &str, p95: f64) -> PhaseReport {
        PhaseReport {
            name: name.to_owned(),
            samples: 1,
            p50_ns: p95,
            p95_ns: p95,
            p99_ns: p95,
            throughput_per_sec: 0.0,
        }
    }

    fn tag_map(tag: &MachineTag) -> serde_json::Map<String, Value> {
        match serde_json::to_value(tag).expect("the tag serializes") {
            Value::Object(map) => map,
            other => panic!("the tag is not a JSON object: {other}"),
        }
    }

    fn baseline_for(tag: &MachineTag, phases: &[(&str, f64)]) -> Baseline {
        Baseline {
            tolerance_percent: 200.0,
            machine_tag: tag_map(tag),
            phases: phases
                .iter()
                .map(|(name, p95_ns)| BaselinePhase {
                    name: (*name).to_owned(),
                    p95_ns: *p95_ns,
                    tolerance_percent: None,
                })
                .collect(),
        }
    }

    fn baseline(tolerance: f64, p95: f64) -> Baseline {
        Baseline {
            tolerance_percent: tolerance,
            machine_tag: tag_map(&tag()),
            phases: vec![BaselinePhase {
                name: "local.getdata.char".to_owned(),
                p95_ns: p95,
                tolerance_percent: None,
            }],
        }
    }

    #[test]
    fn percentiles_nearest_rank() {
        let hundred: Vec<u64> = (1..=100).collect();
        assert_eq!(percentiles(&hundred), (50.0, 95.0, 99.0));

        let thirty: Vec<u64> = (1..=30).collect();
        assert_eq!(percentiles(&thirty), (15.0, 29.0, 30.0));

        assert_eq!(percentiles(&[7]), (7.0, 7.0, 7.0));
    }

    #[test]
    fn report_json_round_trip() {
        let report = sample_report();
        let value = serde_json::to_value(&report).expect("report serializes");
        let object = value.as_object().expect("an object");
        let mut keys: Vec<&str> = object.keys().map(String::as_str).collect();
        keys.sort_unstable();
        assert_eq!(
            keys,
            [
                "cargo_profile",
                "environments",
                "generated_at",
                "iterations",
                "machine_tag",
                "mock_mode",
                "mode",
                "phases",
                "scan_rows",
                "schema",
                "warmup",
            ]
        );
        let machine_tag = value["machine_tag"].as_object().expect("a tag object");
        for key in [
            "iterations",
            "warmup",
            "scan_rows",
            "environments",
            "mock_mode",
        ] {
            assert_eq!(
                machine_tag.get(key),
                value.as_object().expect("an object").get(key),
                "tag {key} agrees with the report"
            );
        }
        assert!(
            machine_tag
                .get("commit")
                .and_then(Value::as_str)
                .is_some_and(|commit| !commit.is_empty()),
            "the tag carries a non-empty commit"
        );

        let phase = value["phases"][0].as_object().expect("a phase object");
        for key in [
            "name",
            "samples",
            "p50_ns",
            "p95_ns",
            "p99_ns",
            "throughput_per_sec",
        ] {
            assert!(phase.contains_key(key), "phase is missing {key}");
        }
        for key in ["p50_ns", "p95_ns", "p99_ns", "throughput_per_sec"] {
            assert!(phase[key].is_number(), "{key} is not a JSON number");
        }

        let text = serde_json::to_string_pretty(&report).expect("report serializes");
        let decoded: Report = serde_json::from_str(&text).expect("report deserializes");
        assert_eq!(decoded.schema, 1);
        assert_eq!(decoded.mode, "local");
        assert_eq!(decoded.phases[0].name, "local.getdata.char");
        assert_eq!(decoded.comparison, None);
    }

    fn sorted_keys(value: &Value) -> Vec<&str> {
        let mut keys: Vec<&str> = value
            .as_object()
            .expect("an object")
            .keys()
            .map(String::as_str)
            .collect();
        keys.sort_unstable();
        keys
    }

    #[test]
    fn mock_report_round_trip() {
        // Both mock transports serialize the same way.
        for transport in ["library", "dll"] {
            let mut report = sample_report();
            report.mode = "mock".to_owned();
            report.target = Some("mock".to_owned());
            report.transport = Some(transport.to_owned());
            report.scan_rows = 250;
            report.environments = 2;
            report.mock_mode = "ok".to_owned();
            report.machine_tag.target = Some("mock".to_owned());
            report.machine_tag.transport = Some(transport.to_owned());
            report.machine_tag.scan_rows = 250;
            report.machine_tag.environments = 2;
            report.machine_tag.mock_mode = "ok".to_owned();
            if transport == "dll" {
                report.machine_tag.dll_sha256 = Some("ab".repeat(32));
            }

            let value = serde_json::to_value(&report).expect("report serializes");
            assert_eq!(value["mode"], "mock");
            assert_eq!(value["target"], "mock");
            assert_eq!(value["transport"], transport);
            assert_eq!(value["machine_tag"]["target"], "mock");
            assert_eq!(value["machine_tag"]["transport"], transport);
            assert_eq!(value["machine_tag"]["scan_rows"], 250);
            assert_eq!(value["machine_tag"]["environments"], 2);
            assert_eq!(value["machine_tag"]["mock_mode"], "ok");
            assert_eq!(value["machine_tag"]["iterations"], 30);
            assert_eq!(value["machine_tag"]["warmup"], 5);
            assert!(value["machine_tag"]["commit"].is_string());
            assert!(!value["machine_tag"].get("jar_sha256").is_some());
            if transport == "dll" {
                assert_eq!(value["machine_tag"]["dll_sha256"], "ab".repeat(32));
            } else {
                assert!(value["machine_tag"].get("dll_sha256").is_none());
            }

            // Exactly the required top-level keys; `comparison` is optional and
            // absent when no baseline was supplied.
            assert_eq!(
                sorted_keys(&value),
                [
                    "cargo_profile",
                    "environments",
                    "generated_at",
                    "iterations",
                    "machine_tag",
                    "mock_mode",
                    "mode",
                    "phases",
                    "scan_rows",
                    "schema",
                    "target",
                    "transport",
                    "warmup",
                ]
            );

            let text = serde_json::to_string_pretty(&report).expect("report serializes");
            let decoded: Report = serde_json::from_str(&text).expect("report deserializes");
            assert_eq!(decoded.target.as_deref(), Some("mock"));
            assert_eq!(decoded.transport.as_deref(), Some(transport));
            assert_eq!(decoded.machine_tag.target.as_deref(), Some("mock"));
            assert_eq!(decoded.machine_tag.transport.as_deref(), Some(transport));
            assert_eq!(decoded.comparison, None);
        }

        // A supplied comparison adds only the optional `comparison` key.
        let mut compared = sample_report();
        compared.mode = "mock".to_owned();
        compared.target = Some("mock".to_owned());
        compared.transport = Some("dll".to_owned());
        compared.machine_tag.target = Some("mock".to_owned());
        compared.machine_tag.transport = Some("dll".to_owned());
        compared.comparison = Some(Comparison {
            matched: true,
            tolerance_percent: 200.0,
            calibrator: None,
            scale: 1.0,
            phases: Vec::new(),
        });
        let value = serde_json::to_value(&compared).expect("report serializes");
        assert_eq!(
            sorted_keys(&value),
            [
                "cargo_profile",
                "comparison",
                "environments",
                "generated_at",
                "iterations",
                "machine_tag",
                "mock_mode",
                "mode",
                "phases",
                "scan_rows",
                "schema",
                "target",
                "transport",
                "warmup",
            ]
        );

        // A `--local` report carries neither optional tag member, names the
        // unused workload defaults, and carries no digest key.
        let local = sample_report();
        let value = serde_json::to_value(&local).expect("report serializes");
        assert_eq!(value["scan_rows"], 1_000_000);
        assert_eq!(value["environments"], 4);
        assert_eq!(value["mock_mode"], "none");
        let machine_tag = value["machine_tag"].as_object().expect("a machine tag");
        assert!(!machine_tag.contains_key("target"));
        assert!(!machine_tag.contains_key("transport"));
        assert!(!machine_tag.contains_key("dll_sha256"));
        assert!(!machine_tag.contains_key("jar_sha256"));
        assert_eq!(machine_tag.get("mock_mode"), Some(&Value::from("none")));
        assert_eq!(machine_tag.get("scan_rows"), Some(&Value::from(1_000_000)));
        assert_eq!(machine_tag.get("environments"), Some(&Value::from(4)));

        // The mock tag compares only against a baseline with the same symmetric
        // tag; a local baseline is a mismatch.
        let mut mock_current = tag();
        mock_current.target = Some("mock".to_owned());
        mock_current.transport = Some("library".to_owned());
        mock_current.mock_mode = "ok".to_owned();
        mock_current.scan_rows = 250;
        mock_current.environments = 2;
        let phases = vec![phase("mock.connect", 100_000.0)];
        let mock_baseline = baseline_for(&mock_current, &[("mock.connect", 100_000.0)]);
        assert!(compare_absolute(&mock_current, &phases, &mock_baseline).matched);
        assert!(!compare_absolute(&mock_current, &phases, &baseline(200.0, 100_000.0)).matched);
    }

    #[test]
    fn comparison_transport_fence() {
        let phases = vec![phase("local.getdata.char", 200.0)];
        let mut mock_current = tag();
        mock_current.target = Some("mock".to_owned());
        mock_current.transport = Some("library".to_owned());

        // A local baseline never matches a mock run.
        let local_baseline = baseline(50.0, 100.0);
        assert!(!compare_absolute(&mock_current, &phases, &local_baseline).matched);

        // A matching mock baseline compares.
        let mut mock_baseline = baseline(50.0, 100.0);
        mock_baseline
            .machine_tag
            .insert("target".to_owned(), Value::String("mock".to_owned()));
        mock_baseline
            .machine_tag
            .insert("transport".to_owned(), Value::String("library".to_owned()));
        assert!(compare_absolute(&mock_current, &phases, &mock_baseline).matched);

        // A different transport is a fence.
        let mut other_transport = baseline(50.0, 100.0);
        other_transport
            .machine_tag
            .insert("target".to_owned(), Value::String("mock".to_owned()));
        other_transport
            .machine_tag
            .insert("transport".to_owned(), Value::String("dll".to_owned()));
        assert!(!compare_absolute(&mock_current, &phases, &other_transport).matched);

        // A mock baseline never matches a local run.
        assert!(!compare_absolute(&tag(), &phases, &mock_baseline).matched);
    }

    #[test]
    fn generated_at_is_rfc3339_utc() {
        let stamp = generated_at();
        let bytes = stamp.as_bytes();
        assert_eq!(bytes.len(), 20, "{stamp}");
        assert_eq!(bytes[4], b'-');
        assert_eq!(bytes[7], b'-');
        assert_eq!(bytes[10], b'T');
        assert_eq!(bytes[13], b':');
        assert_eq!(bytes[16], b':');
        assert_eq!(bytes[19], b'Z');
        let year: u32 = stamp[..4].parse().expect("a year");
        assert!(year >= 1970);
        let month: u32 = stamp[5..7].parse().expect("a month");
        assert!((1..=12).contains(&month));
        let day: u32 = stamp[8..10].parse().expect("a day");
        assert!((1..=31).contains(&day));
        let hour: u32 = stamp[11..13].parse().expect("an hour");
        assert!(hour <= 23);
        let minute: u32 = stamp[14..16].parse().expect("a minute");
        assert!(minute <= 59);
        let second: u32 = stamp[17..19].parse().expect("a second");
        assert!(second <= 59);
    }

    #[test]
    fn comparison_match_and_mismatch() {
        let current = tag();
        let phases = vec![phase("local.getdata.char", 300_000.0)];

        // A matching tag compares the phase and computes the delta. The default
        // tolerance is 200%, so a 200% delta is at the limit, never a
        // regression.
        let matched =
            compare(&current, &phases, &baseline(200.0, 100_000.0), &[]).expect("compared");
        assert!(matched.matched);
        assert_eq!(matched.calibrator, None);
        assert_eq!(matched.scale, 1.0);
        assert_eq!(matched.phases.len(), 1);
        assert!(matched.phases[0].gated);
        assert!((matched.phases[0].delta_percent - 200.0).abs() < 1e-9);
        assert!(!matched.phases[0].regressed);
        assert_eq!(enforced_exit(&matched, true, false), 0);
        assert_eq!(enforced_exit(&matched, true, true), 0);

        // Just above the effective tolerance is a regression.
        let hot_phases = vec![phase("local.getdata.char", 300_001.0)];
        let hot =
            compare(&current, &hot_phases, &baseline(200.0, 100_000.0), &[]).expect("compared");
        assert!(hot.phases[0].regressed);
        assert_eq!(enforced_exit(&hot, true, false), 3);
        assert_eq!(enforced_exit(&hot, true, true), 3);

        // Equality with a custom tolerance is not a regression.
        let at_limit =
            compare(&current, &phases, &baseline(100.0, 200_000.0), &[]).expect("compared");
        assert!((at_limit.phases[0].delta_percent - 50.0).abs() < 1e-9);
        assert!(!at_limit.phases[0].regressed);
        assert_eq!(enforced_exit(&at_limit, true, false), 0);
        assert_eq!(enforced_exit(&at_limit, true, true), 0);

        // A baseline below the gate floor is reported, never gated.
        let small = compare(&current, &phases, &baseline(200.0, 50_000.0), &[]).expect("compared");
        assert!(small.matched);
        assert!(!small.phases[0].gated);
        assert!(!small.phases[0].regressed);
        assert_eq!(enforced_exit(&small, true, false), 0);

        // Report-only mode never gates.
        assert_eq!(enforced_exit(&hot, false, false), 0);
        assert_eq!(enforced_exit(&hot, false, true), 0);

        // A zero baseline p95 maps to delta 0 and never regresses.
        let zero = compare(&current, &phases, &baseline(200.0, 0.0), &[]).expect("compared");
        assert_eq!(zero.phases[0].delta_percent, 0.0);
        assert!(!zero.phases[0].regressed);

        // A negative tolerance flags a faster run, so a floor-anchored
        // baseline regresses whatever the measured speed.
        let faster_phases = vec![phase("local.getdata.char", 50_000.0)];
        let faster = compare(&current, &faster_phases, &baseline(-1000.0, 100_000.0), &[])
            .expect("compared");
        assert!(faster.phases[0].gated);
        assert!(faster.phases[0].regressed);
        assert_eq!(enforced_exit(&faster, true, false), 3);

        // `cpu` is ignored in every comparison: the hosted runner pool mixes
        // CPU models within the same OS build, core count, RAM, and rustc.
        let mut other_cpu = baseline(200.0, 100_000.0);
        other_cpu
            .machine_tag
            .insert("cpu".to_owned(), Value::String("another cpu".to_owned()));
        assert!(
            compare(&current, &phases, &other_cpu, &[])
                .expect("compared")
                .matched
        );

        // A changed matched tag field is a mismatch with no phases. It stays
        // a report unless the caller requires a match.
        let mut changed = baseline(200.0, 100_000.0);
        changed
            .machine_tag
            .insert("os_build".to_owned(), Value::String("19045".to_owned()));
        let mismatched = compare(&current, &phases, &changed, &[]).expect("compared");
        assert!(!mismatched.matched);
        assert!(mismatched.phases.is_empty());
        assert_eq!(enforced_exit(&mismatched, true, false), 0);
        assert_eq!(enforced_exit(&mismatched, true, true), 4);
        assert_eq!(enforced_exit(&mismatched, false, true), 4);
    }

    #[test]
    #[allow(clippy::too_many_lines)]
    fn comparison_normalizes_by_the_calibrator() {
        let current = tag();

        // The baseline: a 500 µs phase, a 40 µs phase, the new calibrator,
        // and the legacy `env.parallel` calibrator.
        let mut base = baseline(25.0, 500_000.0);
        base.phases.push(BaselinePhase {
            name: "cal".to_owned(),
            p95_ns: 1_000_000.0,
            tolerance_percent: None,
        });
        base.phases.push(BaselinePhase {
            name: "legacy".to_owned(),
            p95_ns: 2_000_000.0,
            tolerance_percent: None,
        });
        base.phases.push(BaselinePhase {
            name: "small".to_owned(),
            p95_ns: 40_000.0,
            tolerance_percent: None,
        });

        // The first candidate present in both is chosen and recorded.
        let slow = vec![
            phase("local.getdata.char", 800_000.0),
            phase("cal", 1_600_000.0),
            phase("legacy", 3_200_000.0),
            phase("small", 64_000.0),
        ];
        let compared = compare(&current, &slow, &base, &["cal", "legacy"]).expect("compared");
        assert!(compared.matched);
        assert_eq!(compared.calibrator.as_deref(), Some("cal"));
        assert!((compared.scale - 1.6).abs() < 1e-9);
        // The chosen calibrator is the scale, not a compared phase; the
        // unchosen candidate is compared.
        assert_eq!(compared.phases.len(), 3);
        for phase in &compared.phases {
            assert!(
                phase.delta_percent.abs() < 1e-9,
                "{} delta {}",
                phase.name,
                phase.delta_percent
            );
            assert!(!phase.regressed);
        }
        assert!(compared.phases[0].gated);
        assert!(!compared.phases[2].gated);
        assert_eq!(enforced_exit(&compared, true, false), 0);

        // A phase 40% slower relative to the calibrator is a regression.
        let regressed = vec![
            phase("local.getdata.char", 1_120_000.0),
            phase("cal", 1_600_000.0),
            phase("legacy", 3_200_000.0),
            phase("small", 64_000.0),
        ];
        let compared = compare(&current, &regressed, &base, &["cal", "legacy"]).expect("compared");
        let hot = &compared.phases[0];
        assert!(
            (hot.delta_percent - 40.0).abs() < 1e-9,
            "{}",
            hot.delta_percent
        );
        assert!(hot.regressed);
        assert_eq!(enforced_exit(&compared, true, false), 3);

        // A legacy baseline lacking the new calibrator while the run still has
        // it chooses the legacy calibrator and then fails the missing-phase
        // check on the run's new-calibrator phase.
        let mut legacy_base = base.clone();
        legacy_base.phases.retain(|phase| phase.name != "cal");
        let error = compare(&current, &slow, &legacy_base, &["cal", "legacy"])
            .expect_err("the run's cal phase is missing from the baseline");
        assert!(error.contains("cal"), "{error}");
        assert!(error.contains("baseline"), "{error}");

        // When both sides lack the new calibrator, the legacy fallback
        // succeeds and normalizes by the next candidate.
        let slow_without_cal: Vec<PhaseReport> = slow
            .iter()
            .filter(|phase| phase.name != "cal")
            .cloned()
            .collect();
        let compared = compare(
            &current,
            &slow_without_cal,
            &legacy_base,
            &["cal", "legacy"],
        )
        .expect("compared");
        assert_eq!(compared.calibrator.as_deref(), Some("legacy"));
        assert!((compared.scale - 1.6).abs() < 1e-9);
        assert_eq!(compared.phases.len(), 2);
        for phase in &compared.phases {
            assert!(
                phase.delta_percent.abs() < 1e-9,
                "{} delta {}",
                phase.name,
                phase.delta_percent
            );
        }

        // A normalized comparison does not require the same CPU model: the
        // scale already accounts for machine speed.
        let mut other_cpu = base.clone();
        other_cpu
            .machine_tag
            .insert("cpu".to_owned(), Value::String("another cpu".to_owned()));
        assert!(
            compare(&current, &slow, &other_cpu, &["cal", "legacy"])
                .expect("compared")
                .matched
        );

        // No candidate present in both is a runtime failure naming the side,
        // never a gate verdict.
        let mut missing = base.clone();
        missing
            .phases
            .retain(|phase| phase.name != "cal" && phase.name != "legacy");
        let error = compare(&current, &slow, &missing, &["cal", "legacy"])
            .expect_err("the baseline has no calibrator");
        assert!(
            error.contains("baseline has no calibrator phase"),
            "{error}"
        );
        let error = compare(
            &current,
            &[phase("local.getdata.char", 1.0)],
            &base,
            &["cal", "legacy"],
        )
        .expect_err("the run has no calibrator");
        assert!(error.contains("run has no calibrator phase"), "{error}");

        // Each side has a different candidate: the error names both.
        let mut only_legacy = base.clone();
        only_legacy.phases.retain(|phase| phase.name != "cal");
        let only_cal = vec![
            phase("local.getdata.char", 800_000.0),
            phase("cal", 1_600_000.0),
        ];
        let error = compare(&current, &only_cal, &only_legacy, &["cal", "legacy"])
            .expect_err("no common calibrator");
        assert!(error.contains("the run has cal"), "{error}");
        assert!(error.contains("the baseline has legacy"), "{error}");

        // Neither side has a candidate: the error names both sides.
        let error = compare(
            &current,
            &[phase("local.getdata.char", 1.0)],
            &missing,
            &["cal", "legacy"],
        )
        .expect_err("neither side has a calibrator");
        assert!(
            error.contains("neither the run nor the baseline has a calibrator phase"),
            "{error}"
        );

        // On a machine-tag mismatch, `calibrator` is the first candidate and
        // no phases are compared.
        let mut changed = base.clone();
        changed
            .machine_tag
            .insert("os_build".to_owned(), Value::String("19045".to_owned()));
        let mismatched = compare(&current, &slow, &changed, &["cal", "legacy"]).expect("compared");
        assert!(!mismatched.matched);
        assert_eq!(mismatched.calibrator.as_deref(), Some("cal"));
        assert!(mismatched.phases.is_empty());
    }

    #[test]
    fn dm_baselines_are_valid() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("baselines");
        for (name, target, expected_phases, calibrator) in [
            (
                "mock-dm.json",
                "mock",
                &crate::mock::PHASES[..],
                "mock.calibrate.cpu",
            ),
            (
                "java-h2-dm.json",
                "sidecar",
                &crate::sidecar::PHASES[..],
                "sidecar.calibrate.cpu",
            ),
        ] {
            let path = root.join(name);
            let text = std::fs::read_to_string(&path)
                .unwrap_or_else(|error| panic!("read {}: {error}", path.display()));
            let baseline = parse_baseline(&text).unwrap_or_else(|error| panic!("{name}: {error}"));
            assert_eq!(baseline.tolerance_percent, 200.0, "{name} tolerance");
            let names: Vec<&str> = baseline
                .phases
                .iter()
                .map(|phase| phase.name.as_str())
                .collect();
            assert_eq!(names, expected_phases, "{name} phase order");
            assert!(
                baseline.phases.iter().any(|phase| phase.name == calibrator),
                "{name} has no {calibrator} phase"
            );
            assert!(
                baseline
                    .phases
                    .iter()
                    .any(|phase| phase.p95_ns >= GATE_FLOOR_NS),
                "{name} gates no phase"
            );
            for (key, expected) in [("target", target), ("transport", "dm")] {
                assert_eq!(
                    baseline.machine_tag.get(key).and_then(Value::as_str),
                    Some(expected),
                    "{name} tag {key}"
                );
            }
            assert_eq!(
                baseline
                    .machine_tag
                    .get("driver_registered")
                    .and_then(Value::as_bool),
                Some(true),
                "{name} driver_registered"
            );
            assert!(
                baseline
                    .machine_tag
                    .get("dm_version")
                    .and_then(Value::as_str)
                    .is_some_and(|version| !version.is_empty()),
                "{name} dm_version"
            );
        }
    }

    const SIDECAR_COMMAND: &str = "java -jar samples/java-sample/target/java-sidecar.jar";
    const SIDECAR_PHASES: [&str; 12] = [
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

    fn sidecar_report(transport: &str) -> Report {
        let mut report = sample_report();
        report.mode = "sidecar".to_owned();
        report.target = Some("sidecar".to_owned());
        report.transport = Some(transport.to_owned());
        report.sidecar = Some(SIDECAR_COMMAND.to_owned());
        report.machine_tag.target = Some("sidecar".to_owned());
        report.machine_tag.transport = Some(transport.to_owned());
        report.machine_tag.sidecar = Some(SIDECAR_COMMAND.to_owned());
        report
    }

    #[test]
    fn sidecar_report_round_trip() {
        // Both sidecar transports serialize the same way.
        for transport in ["library", "dll"] {
            let report = sidecar_report(transport);
            let value = serde_json::to_value(&report).expect("report serializes");
            assert_eq!(value["mode"], "sidecar");
            assert_eq!(value["target"], "sidecar");
            assert_eq!(value["transport"], transport);
            assert_eq!(value["sidecar"], SIDECAR_COMMAND);
            assert_eq!(value["machine_tag"]["target"], "sidecar");
            assert_eq!(value["machine_tag"]["transport"], transport);
            assert_eq!(value["machine_tag"]["sidecar"], SIDECAR_COMMAND);

            // Exactly the required top-level keys; `comparison` is optional and
            // absent when no baseline was supplied.
            assert_eq!(
                sorted_keys(&value),
                [
                    "cargo_profile",
                    "environments",
                    "generated_at",
                    "iterations",
                    "machine_tag",
                    "mock_mode",
                    "mode",
                    "phases",
                    "scan_rows",
                    "schema",
                    "sidecar",
                    "target",
                    "transport",
                    "warmup",
                ]
            );

            let text = serde_json::to_string_pretty(&report).expect("report serializes");
            let decoded: Report = serde_json::from_str(&text).expect("report deserializes");
            assert_eq!(decoded.sidecar.as_deref(), Some(SIDECAR_COMMAND));
            assert_eq!(
                decoded.machine_tag.sidecar.as_deref(),
                Some(SIDECAR_COMMAND)
            );
            assert_eq!(decoded.comparison, None);
        }

        // A supplied comparison adds only the optional `comparison` key.
        let mut compared = sidecar_report("library");
        compared.comparison = Some(Comparison {
            matched: true,
            tolerance_percent: 200.0,
            calibrator: None,
            scale: 1.0,
            phases: Vec::new(),
        });
        let value = serde_json::to_value(&compared).expect("report serializes");
        assert_eq!(
            sorted_keys(&value),
            [
                "cargo_profile",
                "comparison",
                "environments",
                "generated_at",
                "iterations",
                "machine_tag",
                "mock_mode",
                "mode",
                "phases",
                "scan_rows",
                "schema",
                "sidecar",
                "target",
                "transport",
                "warmup",
            ]
        );

        // A `--local` report carries none of the three optional members and no
        // top-level `sidecar`.
        let local = sample_report();
        let value = serde_json::to_value(&local).expect("report serializes");
        let machine_tag = value["machine_tag"].as_object().expect("a machine tag");
        for key in ["target", "transport", "sidecar"] {
            assert!(!machine_tag.contains_key(key), "local tag has {key}");
        }
        assert!(
            !value
                .as_object()
                .expect("an object")
                .contains_key("sidecar")
        );

        // A mock report carries `target`/`transport` but no `sidecar`.
        let mut mock = sample_report();
        mock.mode = "mock".to_owned();
        mock.target = Some("mock".to_owned());
        mock.transport = Some("library".to_owned());
        mock.machine_tag.target = Some("mock".to_owned());
        mock.machine_tag.transport = Some("library".to_owned());
        let value = serde_json::to_value(&mock).expect("report serializes");
        let machine_tag = value["machine_tag"].as_object().expect("a machine tag");
        assert_eq!(
            machine_tag.get("target"),
            Some(&Value::String("mock".into()))
        );
        assert_eq!(
            machine_tag.get("transport"),
            Some(&Value::String("library".into()))
        );
        assert!(!machine_tag.contains_key("sidecar"));
        assert!(
            !value
                .as_object()
                .expect("an object")
                .contains_key("sidecar")
        );
    }

    fn sidecar_baseline(command: &str) -> Baseline {
        let mut baseline = baseline(50.0, 100.0);
        baseline
            .machine_tag
            .insert("target".to_owned(), Value::String("sidecar".to_owned()));
        baseline
            .machine_tag
            .insert("transport".to_owned(), Value::String("library".to_owned()));
        baseline
            .machine_tag
            .insert("sidecar".to_owned(), Value::String(command.to_owned()));
        baseline
    }

    #[test]
    fn comparison_sidecar_fence() {
        let phases = vec![phase("local.getdata.char", 200.0)];
        let mut current = tag();
        current.target = Some("sidecar".to_owned());
        current.transport = Some("library".to_owned());
        current.sidecar = Some(SIDECAR_COMMAND.to_owned());

        // A matching sidecar baseline compares.
        assert!(compare_absolute(&current, &phases, &sidecar_baseline(SIDECAR_COMMAND)).matched);

        // A different sidecar command is a fence.
        assert!(!compare_absolute(&current, &phases, &sidecar_baseline("other --serve")).matched);

        // A mock baseline (no `sidecar`) never matches a sidecar run.
        let mut mock_baseline = baseline(50.0, 100.0);
        mock_baseline
            .machine_tag
            .insert("target".to_owned(), Value::String("mock".to_owned()));
        mock_baseline
            .machine_tag
            .insert("transport".to_owned(), Value::String("library".to_owned()));
        assert!(!compare_absolute(&current, &phases, &mock_baseline).matched);

        // A local baseline never matches a sidecar run.
        assert!(!compare_absolute(&current, &phases, &baseline(50.0, 100.0)).matched);

        // A sidecar baseline never matches a mock or local run.
        let sidecar_baseline = sidecar_baseline(SIDECAR_COMMAND);
        let mut mock_current = tag();
        mock_current.target = Some("mock".to_owned());
        mock_current.transport = Some("library".to_owned());
        assert!(!compare_absolute(&mock_current, &phases, &sidecar_baseline).matched);
        assert!(!compare_absolute(&tag(), &phases, &sidecar_baseline).matched);
    }

    fn dm_tag(target: &str) -> MachineTag {
        let mut tag = tag();
        tag.target = Some(target.to_owned());
        tag.transport = Some("dm".to_owned());
        tag.dm_version = Some("10.0.19041.1".to_owned());
        tag.driver_registered = Some(true);
        tag
    }

    #[test]
    fn dm_report_round_trip() {
        let mut report = sample_report();
        report.mode = "mock".to_owned();
        report.target = Some("mock".to_owned());
        report.transport = Some("dm".to_owned());
        report.machine_tag = dm_tag("mock");

        let value = serde_json::to_value(&report).expect("report serializes");
        let object = value.as_object().expect("an object");
        let mut keys: Vec<&str> = object.keys().map(String::as_str).collect();
        keys.sort_unstable();
        assert_eq!(
            keys,
            [
                "cargo_profile",
                "environments",
                "generated_at",
                "iterations",
                "machine_tag",
                "mock_mode",
                "mode",
                "phases",
                "scan_rows",
                "schema",
                "target",
                "transport",
                "warmup",
            ]
        );
        assert_eq!(value["transport"], "dm");
        assert_eq!(value["machine_tag"]["target"], "mock");
        assert_eq!(value["machine_tag"]["transport"], "dm");
        assert_eq!(value["machine_tag"]["dm_version"], "10.0.19041.1");
        assert_eq!(value["machine_tag"]["driver_registered"], true);
        assert!(!object.contains_key("sidecar"));

        let decoded: Report = serde_json::from_value(value).expect("report deserializes");
        assert_eq!(decoded.transport.as_deref(), Some("dm"));
        assert_eq!(
            decoded.machine_tag.dm_version.as_deref(),
            Some("10.0.19041.1")
        );
        assert_eq!(decoded.machine_tag.driver_registered, Some(true));

        // A sidecar DM report adds the `sidecar` members.
        let mut side = report;
        side.mode = "sidecar".to_owned();
        side.target = Some("sidecar".to_owned());
        side.sidecar = Some(SIDECAR_COMMAND.to_owned());
        side.machine_tag = dm_tag("sidecar");
        side.machine_tag.sidecar = Some(SIDECAR_COMMAND.to_owned());
        let value = serde_json::to_value(&side).expect("report serializes");
        assert_eq!(value["sidecar"], SIDECAR_COMMAND);
        assert_eq!(value["machine_tag"]["sidecar"], SIDECAR_COMMAND);
        assert_eq!(value["machine_tag"]["dm_version"], "10.0.19041.1");

        // A linked or built DLL report carries neither DM member.
        for transport in ["library", "dll"] {
            let mut report = sample_report();
            report.mode = "mock".to_owned();
            report.target = Some("mock".to_owned());
            report.transport = Some(transport.to_owned());
            report.machine_tag.target = Some("mock".to_owned());
            report.machine_tag.transport = Some(transport.to_owned());
            let value = serde_json::to_value(&report).expect("report serializes");
            let machine_tag = value["machine_tag"].as_object().expect("a machine tag");
            assert!(!machine_tag.contains_key("dm_version"));
            assert!(!machine_tag.contains_key("driver_registered"));
        }

        // A local report has no `transport` member.
        let local = serde_json::to_value(sample_report()).expect("report serializes");
        assert!(
            !local
                .as_object()
                .expect("an object")
                .contains_key("transport")
        );
    }

    #[test]
    fn comparison_dm_fence() {
        let phases = vec![phase("mock.connect", 1.0)];
        let current = dm_tag("mock");

        let mut dm_baseline = baseline_for(&current, &[("mock.connect", 100.0)]);
        dm_baseline
            .machine_tag
            .insert("target".to_owned(), Value::String("mock".to_owned()));
        dm_baseline
            .machine_tag
            .insert("transport".to_owned(), Value::String("dm".to_owned()));
        dm_baseline.machine_tag.insert(
            "dm_version".to_owned(),
            Value::String("10.0.19041.1".to_owned()),
        );
        dm_baseline
            .machine_tag
            .insert("driver_registered".to_owned(), Value::Bool(true));
        assert!(compare_absolute(&current, &phases, &dm_baseline).matched);

        let mut library_baseline = dm_baseline.clone();
        library_baseline
            .machine_tag
            .insert("transport".to_owned(), Value::String("library".to_owned()));

        let mut sidecar_baseline = dm_baseline.clone();
        sidecar_baseline
            .machine_tag
            .insert("target".to_owned(), Value::String("sidecar".to_owned()));
        sidecar_baseline.machine_tag.insert(
            "sidecar".to_owned(),
            Value::String(SIDECAR_COMMAND.to_owned()),
        );

        let mut old_version = dm_baseline.clone();
        old_version.machine_tag.insert(
            "dm_version".to_owned(),
            Value::String("10.0.17763.1".to_owned()),
        );

        let mut not_registered = dm_baseline.clone();
        not_registered
            .machine_tag
            .insert("driver_registered".to_owned(), Value::Bool(false));

        for baseline in [
            baseline(50.0, 100.0),
            library_baseline,
            sidecar_baseline,
            old_version,
            not_registered,
        ] {
            let comparison = compare_absolute(&current, &phases, &baseline);
            assert!(!comparison.matched);
            assert!(comparison.phases.is_empty());
            assert_eq!(enforced_exit(&comparison, true, false), 0);
            assert_eq!(enforced_exit(&comparison, true, true), 4);
        }
    }

    #[test]
    #[ignore = "requires the checked-in Java/H2 baseline committed after implementation"]
    fn java_h2_baseline_is_valid() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("baselines/java-h2.json");
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("read {}: {error}", path.display()));
        let value: Value = serde_json::from_str(&text).expect("the baseline parses");
        assert_eq!(value["schema"].as_u64(), Some(1));
        assert_eq!(value["mode"], "sidecar");
        assert_eq!(value["tolerance_percent"].as_f64(), Some(200.0));
        assert_eq!(value["machine_tag"]["target"], "sidecar");
        assert!(value["machine_tag"]["transport"].is_string());
        assert!(value["machine_tag"]["sidecar"].is_string());

        let names: Vec<&str> = value["phases"]
            .as_array()
            .expect("a phase array")
            .iter()
            .map(|phase| phase["name"].as_str().expect("a phase name"))
            .collect();
        assert_eq!(names, SIDECAR_PHASES, "phase order");
        for phase in value["phases"].as_array().expect("a phase array") {
            let p95 = phase["p95_ns"].as_f64().expect("a numeric p95");
            assert!(p95.is_finite() && p95 >= 0.0, "p95_ns = {p95}");
        }

        let parsed = parse_baseline(&text).expect("parse_baseline accepts it");
        assert_eq!(parsed.tolerance_percent, 200.0);
    }

    #[test]
    fn per_phase_tolerance_and_default_200() {
        let current = tag();
        let phases = vec![phase("local.getdata.char", 175_000.0)];

        // A baseline without a top-level tolerance defaults to 200%.
        let baseline_json = serde_json::json!({
            "schema": 1,
            "mode": "local",
            "machine_tag": tag_map(&current),
            "phases": [{"name": "local.getdata.char", "p95_ns": 100_000.0}],
        });
        let parsed = parse_baseline(&baseline_json.to_string()).expect("the baseline parses");
        assert_eq!(parsed.tolerance_percent, 200.0);
        assert_eq!(parsed.phases[0].tolerance_percent, None);

        let compared = compare_absolute(&current, &phases, &parsed);
        assert_eq!(compared.tolerance_percent, 200.0);
        assert_eq!(compared.phases[0].tolerance_percent, 200.0);
        assert!(!compared.phases[0].regressed);

        // A per-phase override is the effective tolerance for that phase; the
        // top-level `comparison.tolerance_percent` stays the baseline value.
        let mut overridden = parsed.clone();
        overridden.phases[0].tolerance_percent = Some(75.0);
        let at_limit = compare_absolute(&current, &phases, &overridden);
        assert_eq!(at_limit.tolerance_percent, 200.0);
        assert_eq!(at_limit.phases[0].tolerance_percent, 75.0);
        assert!(!at_limit.phases[0].regressed);

        let above_phases = vec![phase("local.getdata.char", 175_001.0)];
        let above = compare_absolute(&current, &above_phases, &overridden);
        assert_eq!(above.phases[0].tolerance_percent, 75.0);
        assert!(above.phases[0].regressed);
        assert_eq!(enforced_exit(&above, true, false), 3);

        // A top-level tolerance applies to a phase without an override.
        let mut top_level = parsed;
        top_level.tolerance_percent = 50.0;
        let regressed = compare_absolute(&current, &phases, &top_level);
        assert_eq!(regressed.tolerance_percent, 50.0);
        assert_eq!(regressed.phases[0].tolerance_percent, 50.0);
        assert!(regressed.phases[0].regressed);
    }

    #[test]
    fn symmetric_tag_match() {
        let mut current = tag();
        let phases = vec![phase("local.getdata.char", 300_000.0)];
        let base = baseline(200.0, 100_000.0);
        assert!(compare_absolute(&current, &phases, &base).matched);

        // A current key missing from the baseline is a mismatch.
        current.dll_sha256 = Some("ab".repeat(32));
        assert!(!compare_absolute(&current, &phases, &base).matched);
        current.dll_sha256 = None;

        // A baseline key missing from the current tag is a mismatch.
        let mut missing_current = base.clone();
        missing_current
            .machine_tag
            .insert("jar_sha256".to_owned(), Value::String("cd".repeat(32)));
        assert!(!compare_absolute(&current, &phases, &missing_current).matched);

        // An extra baseline key is a mismatch.
        let mut extra_baseline = base.clone();
        extra_baseline
            .machine_tag
            .insert("extra".to_owned(), Value::String("value".to_owned()));
        assert!(!compare_absolute(&current, &phases, &extra_baseline).matched);

        // A changed value is a mismatch.
        let mut changed = base;
        changed
            .machine_tag
            .insert("rustc".to_owned(), Value::String("rustc other".to_owned()));
        assert!(!compare_absolute(&current, &phases, &changed).matched);

        // `commit` is ignored in every comparison: the git HEAD changes on
        // every push, so a checked-in baseline can never match it.
        let mut changed_commit = baseline(200.0, 100_000.0);
        changed_commit
            .machine_tag
            .insert("commit".to_owned(), Value::String("fedcba".to_owned()));
        assert!(compare_absolute(&current, &phases, &changed_commit).matched);

        // `cpu` is ignored in every comparison: the hosted runner pool mixes
        // CPU models within the same OS build, core count, RAM, and rustc.
        let normalized_phases = vec![
            phase("cal", 1_000_000.0),
            phase("local.getdata.char", 300_000.0),
        ];
        let normalized_base = baseline_for(
            &current,
            &[("cal", 1_000_000.0), ("local.getdata.char", 100_000.0)],
        );

        let mut missing_cpu = normalized_base.clone();
        missing_cpu.machine_tag.remove("cpu");
        let compared = compare(&current, &normalized_phases, &missing_cpu, &["cal"])
            .expect("a normalized comparison");
        assert!(compared.matched, "a missing cpu matches normalized");
        let mut absolute_missing_cpu = baseline(200.0, 100_000.0);
        absolute_missing_cpu.machine_tag.remove("cpu");
        assert!(compare_absolute(&current, &phases, &absolute_missing_cpu).matched);

        let mut other_cpu = normalized_base;
        other_cpu
            .machine_tag
            .insert("cpu".to_owned(), Value::String("another cpu".to_owned()));
        assert!(
            compare(&current, &normalized_phases, &other_cpu, &["cal"])
                .expect("a normalized comparison")
                .matched
        );
        let mut absolute_other_cpu = baseline(200.0, 100_000.0);
        absolute_other_cpu
            .machine_tag
            .insert("cpu".to_owned(), Value::String("another cpu".to_owned()));
        assert!(compare_absolute(&current, &phases, &absolute_other_cpu).matched);
    }

    #[test]
    fn normalized_ignores_identity_keys() {
        let mut base_tag = tag();
        base_tag.dll_sha256 = Some("aa".repeat(32));
        base_tag.jar_sha256 = Some("aa".repeat(32));
        let phases = vec![
            phase("cal", 1_000_000.0),
            phase("local.getdata.char", 100_000.0),
        ];
        let base = baseline_for(
            &base_tag,
            &[("cal", 1_000_000.0), ("local.getdata.char", 100_000.0)],
        );
        let normalized = |current: &MachineTag, baseline: &Baseline| {
            compare(current, &phases, baseline, &["cal"])
                .expect("a normalized comparison")
                .matched
        };
        let absolute = |current: &MachineTag, baseline: &Baseline| {
            compare(current, &phases, baseline, &[])
                .expect("an absolute comparison")
                .matched
        };

        // normalized: changed identity values still match.
        let mut changed_commit = base_tag.clone();
        changed_commit.commit = "f".repeat(40);
        assert!(normalized(&changed_commit, &base));
        let mut changed_cpu = base_tag.clone();
        changed_cpu.cpu = "another cpu".to_owned();
        assert!(normalized(&changed_cpu, &base));
        let mut changed_dll = base_tag.clone();
        changed_dll.dll_sha256 = Some("bb".repeat(32));
        assert!(normalized(&changed_dll, &base));
        let mut changed_jar = base_tag.clone();
        changed_jar.jar_sha256 = Some("bb".repeat(32));
        assert!(normalized(&changed_jar, &base));

        // normalized: each identity key present only on the baseline still
        // matches (missing from the current tag).
        let mut missing_commit = tag_map(&base_tag);
        missing_commit.remove("commit");
        assert!(tag_maps_match(&missing_commit, &base.machine_tag, true));
        let mut missing_cpu = tag_map(&base_tag);
        missing_cpu.remove("cpu");
        assert!(tag_maps_match(&missing_cpu, &base.machine_tag, true));
        let mut no_dll = base_tag.clone();
        no_dll.dll_sha256 = None;
        assert!(normalized(&no_dll, &base));
        let mut no_jar = base_tag.clone();
        no_jar.jar_sha256 = None;
        assert!(normalized(&no_jar, &base));

        // normalized: each identity key present only on the current tag still
        // matches (absent from the baseline).
        let mut no_base_commit = base.clone();
        no_base_commit.machine_tag.remove("commit");
        assert!(normalized(&base_tag, &no_base_commit));
        let mut no_base_cpu = base.clone();
        no_base_cpu.machine_tag.remove("cpu");
        assert!(normalized(&base_tag, &no_base_cpu));
        let mut no_base_dll = base.clone();
        no_base_dll.machine_tag.remove("dll_sha256");
        assert!(normalized(&base_tag, &no_base_dll));
        let mut no_base_jar = base.clone();
        no_base_jar.machine_tag.remove("jar_sha256");
        assert!(normalized(&base_tag, &no_base_jar));

        // absolute: `commit` and `cpu` are ignored in every comparison, so a
        // changed value and each presence/absence difference still match.
        assert!(absolute(&changed_commit, &base));
        assert!(tag_maps_match(&missing_commit, &base.machine_tag, false));
        assert!(absolute(&base_tag, &no_base_commit));
        assert!(absolute(&changed_cpu, &base));
        assert!(tag_maps_match(&missing_cpu, &base.machine_tag, false));
        assert!(absolute(&base_tag, &no_base_cpu));

        // absolute: the artifact digests are still matched, so each changed
        // value and each presence/absence difference mismatches.
        assert!(!absolute(&changed_dll, &base));
        assert!(!absolute(&changed_jar, &base));
        assert!(!absolute(&no_dll, &base));
        assert!(!absolute(&no_jar, &base));
        assert!(!absolute(&base_tag, &no_base_dll));
        assert!(!absolute(&base_tag, &no_base_jar));

        // normalized: a changed non-provenance key still mismatches.
        let mut other = base_tag.clone();
        other.cargo_profile = "release".to_owned();
        assert!(!normalized(&other, &base));
        other = base_tag.clone();
        other.target = Some("mock".to_owned());
        assert!(!normalized(&other, &base));
        other = base_tag.clone();
        other.rustc = "rustc other".to_owned();
        assert!(!normalized(&other, &base));
        other = base_tag.clone();
        other.iterations = 31;
        assert!(!normalized(&other, &base));
        other = base_tag.clone();
        other.warmup = 6;
        assert!(!normalized(&other, &base));
        other = base_tag.clone();
        other.scan_rows = 1_001;
        assert!(!normalized(&other, &base));
        other = base_tag.clone();
        other.environments = 2;
        assert!(!normalized(&other, &base));
        other = base_tag;
        other.mock_mode = "bench".to_owned();
        assert!(!normalized(&other, &base));
    }

    #[test]
    fn missing_phase_is_an_error() {
        let current = tag();
        let phases = vec![phase("phase.a", 300_000.0), phase("phase.b", 300_000.0)];
        let base = baseline_for(&current, &[("phase.a", 100_000.0), ("phase.b", 100_000.0)]);
        assert!(compare_absolute(&current, &phases, &base).matched);

        // A current phase absent from the baseline is an error naming the
        // phase and the baseline side, never a silent skip.
        let mut missing_baseline = base.clone();
        missing_baseline
            .phases
            .retain(|baseline_phase| baseline_phase.name != "phase.b");
        let error = compare(&current, &phases, &missing_baseline, &[])
            .expect_err("the baseline lacks phase.b");
        assert!(error.contains("phase.b"), "{error}");
        assert!(error.contains("baseline"), "{error}");

        // A baseline phase absent from the run is an error naming the phase
        // and the run side.
        let mut missing_run = base;
        missing_run.phases.push(BaselinePhase {
            name: "phase.c".to_owned(),
            p95_ns: 100_000.0,
            tolerance_percent: None,
        });
        let error =
            compare(&current, &phases, &missing_run, &[]).expect_err("the run lacks phase.c");
        assert!(error.contains("phase.c"), "{error}");
        assert!(error.contains("run"), "{error}");

        // The chosen calibrator is excluded from both checks.
        let cal_phases = vec![phase("cal", 1_000_000.0), phase("phase.a", 300_000.0)];
        let cal_base = baseline_for(&current, &[("cal", 1_000_000.0), ("phase.a", 100_000.0)]);
        let compared = compare(&current, &cal_phases, &cal_base, &["cal"])
            .expect("the calibrator is excluded");
        assert!(compared.matched);
        assert_eq!(compared.phases.len(), 1);
        assert_eq!(compared.phases[0].name, "phase.a");
    }
}
