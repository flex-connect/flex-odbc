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
}

fn default_tolerance() -> f64 {
    50.0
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
            })
            .collect(),
    })
}

/// The tag keys a normalized comparison records but never matches.
///
/// The CPU model is recorded for provenance only: a comparison normalized by
/// the target's calibrator phase already accounts for machine speed, so every
/// runner CPU model compares against the same baseline. The hosted pool mixes
/// models whose absolute p95s differ by up to 1.7x while the normalized ratios
/// agree within about 10%. An absolute comparison (no calibrator) still
/// requires the same model.
const UNMATCHED_TAG_KEYS: [&str; 1] = ["cpu"];

/// Compare the current run against a validated baseline.
///
/// `matched` is true only when every key the baseline tag records equals the
/// current tag's value, and every optional key the current tag records
/// (`target`, `transport`, `sidecar`, `dm_version`, `driver_registered`) is
/// present and equal in the baseline tag. A mismatch produces no phase entries
/// and never gates; `calibrator` is then the first candidate (absent when the
/// preference list is empty).
///
/// `calibrators` is the preference list of calibrator phase names. The first
/// name present in both the run and the baseline is chosen and recorded as
/// `calibrator`; each compared phase's p95 is divided by the run's
/// machine-speed scale (the run's calibrator p95 over the baseline's), so a
/// slower or faster runner does not read as a regression. The chosen
/// calibrator phase itself is the scale and is not compared, and the CPU model
/// joins the [`UNMATCHED_TAG_KEYS`] set because the ratio already accounts for
/// it. An empty preference list is an absolute comparison: no calibrator, a
/// scale of `1.0`, and the CPU model must match. When no candidate is present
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

    let compared = phases
        .iter()
        .filter(|phase| Some(phase.name.as_str()) != calibrator)
        .filter_map(|phase| {
            let baseline_phase = baseline
                .phases
                .iter()
                .find(|candidate| candidate.name == phase.name)?;
            let delta_percent = if baseline_phase.p95_ns <= 0.0 {
                0.0
            } else {
                100.0 * (phase.p95_ns / scale - baseline_phase.p95_ns) / baseline_phase.p95_ns
            };
            let gated = baseline_phase.p95_ns >= GATE_FLOOR_NS;
            Some(ComparisonPhase {
                name: phase.name.clone(),
                baseline_p95_ns: baseline_phase.p95_ns,
                current_p95_ns: phase.p95_ns,
                delta_percent,
                tolerance_percent: baseline.tolerance_percent,
                gated,
                regressed: gated && delta_percent > baseline.tolerance_percent,
            })
        })
        .collect();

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

fn tag_matches(current: &MachineTag, baseline: &Baseline, normalized: bool) -> bool {
    let Ok(current_tag) = serde_json::to_value(current) else {
        return false;
    };
    let keys_match = baseline
        .machine_tag
        .iter()
        .filter(|(key, _)| !(normalized && UNMATCHED_TAG_KEYS.contains(&key.as_str())))
        .all(|(key, expected)| {
            current_tag
                .get(key)
                .is_some_and(|actual| actual == expected)
        });
    let optional_matches = [
        "target",
        "transport",
        "sidecar",
        "dm_version",
        "driver_registered",
    ]
    .iter()
    .all(|key| match current_tag.get(*key) {
        Some(actual) => baseline.machine_tag.get(*key) == Some(actual),
        None => true,
    });
    keys_match && optional_matches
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
            cargo_profile: cargo_profile().to_owned(),
            machine_tag: crate::machine::detect(),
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
            dm_version: None,
            driver_registered: None,
            target: None,
            transport: None,
            sidecar: None,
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

    fn baseline(tolerance: f64, p95: f64) -> Baseline {
        let mut machine_tag = serde_json::Map::new();
        for (key, value) in [
            ("os", "windows".to_owned()),
            ("os_build", "22631".to_owned()),
            ("arch", "x86_64".to_owned()),
            ("cpu", "cpu".to_owned()),
        ] {
            machine_tag.insert(key.to_owned(), Value::String(value));
        }
        machine_tag.insert("logical_cores".to_owned(), Value::from(20));
        machine_tag.insert("ram_bytes".to_owned(), Value::from(1));
        machine_tag.insert("rustc".to_owned(), Value::String("rustc test".to_owned()));
        machine_tag.insert(
            "cargo_profile".to_owned(),
            Value::String("debug".to_owned()),
        );
        Baseline {
            tolerance_percent: tolerance,
            machine_tag,
            phases: vec![BaselinePhase {
                name: "local.getdata.char".to_owned(),
                p95_ns: p95,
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
                "generated_at",
                "iterations",
                "machine_tag",
                "mode",
                "phases",
                "schema",
                "warmup",
            ]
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
            report.machine_tag.target = Some("mock".to_owned());
            report.machine_tag.transport = Some(transport.to_owned());

            let value = serde_json::to_value(&report).expect("report serializes");
            assert_eq!(value["mode"], "mock");
            assert_eq!(value["target"], "mock");
            assert_eq!(value["transport"], transport);
            assert_eq!(value["machine_tag"]["target"], "mock");
            assert_eq!(value["machine_tag"]["transport"], transport);

            // Exactly the required top-level keys; `comparison` is optional and
            // absent when no baseline was supplied.
            assert_eq!(
                sorted_keys(&value),
                [
                    "cargo_profile",
                    "generated_at",
                    "iterations",
                    "machine_tag",
                    "mode",
                    "phases",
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
            tolerance_percent: 50.0,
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
                "generated_at",
                "iterations",
                "machine_tag",
                "mode",
                "phases",
                "schema",
                "target",
                "transport",
                "warmup",
            ]
        );

        // A `--local` report carries neither optional tag member.
        let local = sample_report();
        let value = serde_json::to_value(&local).expect("report serializes");
        let machine_tag = value["machine_tag"].as_object().expect("a machine tag");
        assert!(!machine_tag.contains_key("target"));
        assert!(!machine_tag.contains_key("transport"));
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
        let phases = vec![phase("local.getdata.char", 200_000.0)];

        // A matching tag compares the phase and computes the delta.
        let matched =
            compare(&current, &phases, &baseline(50.0, 100_000.0), &[]).expect("compared");
        assert!(matched.matched);
        assert_eq!(matched.calibrator, None);
        assert_eq!(matched.scale, 1.0);
        assert_eq!(matched.phases.len(), 1);
        assert!(matched.phases[0].gated);
        assert!((matched.phases[0].delta_percent - 100.0).abs() < 1e-9);
        assert!(matched.phases[0].regressed);
        assert_eq!(enforced_exit(&matched, true, false), 3);
        assert_eq!(enforced_exit(&matched, true, true), 3);

        // Equality with the tolerance is not a regression.
        let at_limit =
            compare(&current, &phases, &baseline(100.0, 100_000.0), &[]).expect("compared");
        assert!(!at_limit.phases[0].regressed);
        assert_eq!(enforced_exit(&at_limit, true, false), 0);
        assert_eq!(enforced_exit(&at_limit, true, true), 0);

        // A baseline below the gate floor is reported, never gated.
        let small = compare(&current, &phases, &baseline(50.0, 50_000.0), &[]).expect("compared");
        assert!(small.matched);
        assert!(!small.phases[0].gated);
        assert!(!small.phases[0].regressed);
        assert_eq!(enforced_exit(&small, true, false), 0);

        // Report-only mode never gates.
        assert_eq!(enforced_exit(&matched, false, false), 0);
        assert_eq!(enforced_exit(&matched, false, true), 0);

        // A zero baseline p95 maps to delta 0 and never regresses.
        let zero = compare(&current, &phases, &baseline(50.0, 0.0), &[]).expect("compared");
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

        // An absolute comparison still requires the same CPU model.
        let mut other_cpu = baseline(50.0, 100_000.0);
        other_cpu
            .machine_tag
            .insert("cpu".to_owned(), Value::String("another cpu".to_owned()));
        assert!(
            !compare(&current, &phases, &other_cpu, &[])
                .expect("compared")
                .matched
        );

        // A changed matched tag field is a mismatch with no phases. It stays
        // a report unless the caller requires a match.
        let mut changed = baseline(50.0, 100_000.0);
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
        });
        base.phases.push(BaselinePhase {
            name: "legacy".to_owned(),
            p95_ns: 2_000_000.0,
        });
        base.phases.push(BaselinePhase {
            name: "small".to_owned(),
            p95_ns: 40_000.0,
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

        // A legacy baseline lacking the new calibrator falls back to the next
        // candidate.
        let mut legacy_base = base.clone();
        legacy_base.phases.retain(|phase| phase.name != "cal");
        let compared =
            compare(&current, &slow, &legacy_base, &["cal", "legacy"]).expect("compared");
        assert_eq!(compared.calibrator.as_deref(), Some("legacy"));
        assert!((compared.scale - 1.6).abs() < 1e-9);
        // `cal` has no baseline entry and is skipped; the rest normalize by
        // `legacy`.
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
            assert_eq!(baseline.tolerance_percent, 30.0, "{name} tolerance");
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
                    "generated_at",
                    "iterations",
                    "machine_tag",
                    "mode",
                    "phases",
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
            tolerance_percent: 50.0,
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
                "generated_at",
                "iterations",
                "machine_tag",
                "mode",
                "phases",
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
                "generated_at",
                "iterations",
                "machine_tag",
                "mode",
                "phases",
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

        let mut dm_baseline = baseline(50.0, 100.0);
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
        assert_eq!(value["tolerance_percent"].as_f64(), Some(50.0));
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
        assert_eq!(parsed.tolerance_percent, 50.0);
    }
}
