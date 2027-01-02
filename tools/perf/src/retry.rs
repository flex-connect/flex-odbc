//! Single-phase retry-on-failure for the comparison gate.
//!
//! When a comparison against a baseline reports a regressed phase, the tool
//! re-runs only that phase (on a fresh connection) and replaces its samples,
//! up to [`MAX_RETRIES`] times. A transient spike on a shared runner clears on
//! the retry; a systematic slowdown (a slower CPU model the calibrator does not
//! fully normalize, or a real regression) stays regressed and still fails the
//! gate. The calibrator is never re-run: the scale stays the one the recorded
//! run measured, so a retry cannot move the goalposts for every other phase.
//!
//! The retry loop is bounded twice: each phase is retried at most
//! [`MAX_RETRIES`] times, and the whole loop stops once it has spent
//! [`RETRY_BUDGET`] re-running phases, so a run where many phases regressed
//! cannot turn a gate failure into a job timeout.
//!
//! The pause between retries is [`COOLDOWN`] unless the test-only
//! `FLEX_ODBC_PERF_RETRY_COOLDOWN_MS` environment variable overrides it with a
//! non-negative integer millisecond count (unset, invalid, or negative values
//! keep [`COOLDOWN`]). Benchmark tests set it to `0` so retry coverage does not
//! pay the pause; a recorded run leaves it unset.

use std::time::{Duration, Instant};

use crate::machine::MachineTag;
use crate::report::{self, Baseline, Comparison, PhaseReport, PhaseSamples, RetryReport};

/// The maximum number of single-phase retries after a regression.
pub(crate) const MAX_RETRIES: usize = 3;

/// The pause before each retry, letting transient runner load settle.
pub(crate) const COOLDOWN: Duration = Duration::from_secs(1);

/// The test-only environment variable overriding [`COOLDOWN`] in milliseconds.
const COOLDOWN_ENV: &str = "FLEX_ODBC_PERF_RETRY_COOLDOWN_MS";

/// The total time the retry loop may spend re-running phases.
pub(crate) const RETRY_BUDGET: Duration = Duration::from_secs(120);

/// The configured pause before each retry.
///
/// Reads the test-only `FLEX_ODBC_PERF_RETRY_COOLDOWN_MS` environment variable;
/// unset, invalid, or negative values return [`COOLDOWN`].
pub(crate) fn cooldown() -> Duration {
    let value = std::env::var(COOLDOWN_ENV).ok();
    cooldown_from_value(value.as_deref())
}

/// Parse a `FLEX_ODBC_PERF_RETRY_COOLDOWN_MS` value into a cooldown. Only a
/// non-negative integer millisecond count overrides [`COOLDOWN`].
fn cooldown_from_value(value: Option<&str>) -> Duration {
    value
        .and_then(|text| text.parse::<u64>().ok())
        .map_or(COOLDOWN, Duration::from_millis)
}

/// Compare `phases` against `baseline`, re-running only the regressed phases
/// (each up to [`MAX_RETRIES`] times, within `budget`) and replacing their
/// samples with the fresh measurement before re-comparing.
///
/// `rerun` receives one regressed phase name and must return fresh samples for
/// exactly that phase. `sleep` is called with [`COOLDOWN`] before each retry;
/// tests pass a no-op.
pub(crate) fn compare_with_retry(
    machine_tag: &MachineTag,
    mut phases: Vec<PhaseReport>,
    baseline: &Baseline,
    calibrators: &[&str],
    mut rerun: impl FnMut(&[&str]) -> Result<Vec<PhaseSamples>, String>,
    mut sleep: impl FnMut(Duration),
    budget: Duration,
) -> Result<(Vec<PhaseReport>, Comparison, Option<RetryReport>), String> {
    let started = Instant::now();
    let mut comparison = report::compare(machine_tag, &phases, baseline, calibrators)?;
    let mut attempts = 0usize;
    let mut retried: Vec<String> = Vec::new();
    while attempts < MAX_RETRIES && comparison.matched {
        let regressed: Vec<String> = comparison
            .phases
            .iter()
            .filter(|phase| phase.regressed)
            .map(|phase| phase.name.clone())
            .collect();
        if regressed.is_empty() {
            break;
        }
        let mut retried_any = false;
        for name in &regressed {
            if started.elapsed() >= budget {
                break;
            }
            sleep(COOLDOWN);
            let fresh = rerun(&[name.as_str()])?;
            replace_samples(&mut phases, &[name.as_str()], &fresh)?;
            retried_any = true;
            if !retried.contains(name) {
                retried.push(name.clone());
            }
        }
        if !retried_any {
            break;
        }
        attempts += 1;
        comparison = report::compare(machine_tag, &phases, baseline, calibrators)?;
    }
    let retry = if attempts == 0 {
        None
    } else {
        let phases = phases
            .iter()
            .filter(|phase| retried.iter().any(|name| name == &phase.name))
            .map(|phase| phase.name.clone())
            .collect();
        Some(RetryReport { attempts, phases })
    };
    Ok((phases, comparison, retry))
}

/// Replace the samples of the requested phase with the fresh measurement.
fn replace_samples(
    phases: &mut [PhaseReport],
    requested: &[&str],
    fresh: &[PhaseSamples],
) -> Result<(), String> {
    for name in requested {
        let count = fresh.iter().filter(|sample| sample.name == *name).count();
        if count != 1 {
            return Err(format!(
                "retry returned {count} measurements for phase {name}; expected 1"
            ));
        }
    }
    for sample in fresh {
        if !requested.contains(&sample.name) {
            return Err(format!("retry returned unexpected phase {}", sample.name));
        }
    }
    for sample in fresh {
        let report = sample.to_report();
        let slot = phases
            .iter_mut()
            .find(|phase| phase.name == report.name)
            .ok_or_else(|| format!("retry returned unknown phase {}", report.name))?;
        *slot = report;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::report::BaselinePhase;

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

    fn tag_map(tag: &MachineTag) -> serde_json::Map<String, serde_json::Value> {
        match serde_json::to_value(tag).expect("the tag serializes") {
            serde_json::Value::Object(map) => map,
            other => panic!("the tag is not a JSON object: {other}"),
        }
    }

    fn baseline_for(phases: &[(&str, f64)]) -> Baseline {
        Baseline {
            tolerance_percent: 200.0,
            machine_tag: tag_map(&tag()),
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

    fn samples(name: &'static str, p95: u64) -> PhaseSamples {
        PhaseSamples {
            name,
            samples: vec![p95],
        }
    }

    #[test]
    fn no_regression_does_not_retry() {
        let baseline = baseline_for(&[("a", 100_000.0), ("b", 100_000.0)]);
        let phases = vec![phase("a", 100_000.0), phase("b", 100_000.0)];
        let mut reruns = 0usize;
        let mut sleeps = 0usize;
        let (phases, comparison, retry) = compare_with_retry(
            &tag(),
            phases,
            &baseline,
            &[],
            |_| {
                reruns += 1;
                Ok(Vec::new())
            },
            |_| sleeps += 1,
            RETRY_BUDGET,
        )
        .expect("a comparison");
        assert_eq!(reruns, 0);
        assert_eq!(sleeps, 0);
        assert_eq!(retry, None);
        assert!(comparison.phases.iter().all(|phase| !phase.regressed));
        assert_eq!(phases.len(), 2);
    }

    #[test]
    fn tag_mismatch_does_not_retry() {
        let mut baseline = baseline_for(&[("a", 100_000.0)]);
        baseline.machine_tag.insert(
            "os_build".to_owned(),
            serde_json::Value::String("other".to_owned()),
        );
        let phases = vec![phase("a", 1_000_000.0)];
        let mut reruns = 0usize;
        let (_, comparison, retry) = compare_with_retry(
            &tag(),
            phases,
            &baseline,
            &[],
            |_| {
                reruns += 1;
                Ok(Vec::new())
            },
            |_| {},
            RETRY_BUDGET,
        )
        .expect("a comparison");
        assert_eq!(reruns, 0);
        assert!(!comparison.matched);
        assert_eq!(retry, None);
    }

    #[test]
    fn retry_passes_on_the_first_attempt() {
        let baseline = baseline_for(&[("a", 100_000.0), ("b", 100_000.0)]);
        let phases = vec![phase("a", 1_000_000.0), phase("b", 100_000.0)];
        let mut calls: Vec<Vec<String>> = Vec::new();
        let mut sleeps: Vec<Duration> = Vec::new();
        let (phases, comparison, retry) = compare_with_retry(
            &tag(),
            phases,
            &baseline,
            &[],
            |names| {
                calls.push(names.iter().map(|name| (*name).to_owned()).collect());
                Ok(vec![samples("a", 100_000)])
            },
            |duration| sleeps.push(duration),
            RETRY_BUDGET,
        )
        .expect("a comparison");
        assert_eq!(calls, vec![vec!["a".to_owned()]]);
        assert_eq!(sleeps, vec![COOLDOWN]);
        assert_eq!(
            retry,
            Some(RetryReport {
                attempts: 1,
                phases: vec!["a".to_owned()],
            })
        );
        assert!(comparison.phases.iter().all(|phase| !phase.regressed));
        assert_eq!(phases[0].p95_ns, 100_000.0);
        assert_eq!(phases[1].p95_ns, 100_000.0);
    }

    #[test]
    fn retry_stops_after_max_retries() {
        let baseline = baseline_for(&[("a", 100_000.0)]);
        let phases = vec![phase("a", 1_000_000.0)];
        let mut calls = 0usize;
        let mut sleeps = 0usize;
        let (_, comparison, retry) = compare_with_retry(
            &tag(),
            phases,
            &baseline,
            &[],
            |_| {
                calls += 1;
                Ok(vec![samples("a", 1_000_000)])
            },
            |_| sleeps += 1,
            RETRY_BUDGET,
        )
        .expect("a comparison");
        assert_eq!(calls, MAX_RETRIES);
        assert_eq!(sleeps, MAX_RETRIES);
        assert_eq!(
            retry,
            Some(RetryReport {
                attempts: MAX_RETRIES,
                phases: vec!["a".to_owned()],
            })
        );
        assert!(comparison.phases[0].regressed);
    }

    #[test]
    fn retry_only_reruns_still_regressed_phases() {
        let baseline = baseline_for(&[("a", 100_000.0), ("b", 100_000.0), ("c", 100_000.0)]);
        let phases = vec![
            phase("a", 1_000_000.0),
            phase("b", 1_000_000.0),
            phase("c", 100_000.0),
        ];
        let mut calls: Vec<Vec<String>> = Vec::new();
        let (phases, comparison, retry) = compare_with_retry(
            &tag(),
            phases,
            &baseline,
            &[],
            |names| {
                calls.push(names.iter().map(|name| (*name).to_owned()).collect());
                if names.len() == 1 && names[0] == "a" {
                    Ok(vec![samples("a", 100_000)])
                } else if calls.len() == 2 {
                    Ok(vec![samples("b", 1_000_000)])
                } else {
                    Ok(vec![samples("b", 100_000)])
                }
            },
            |_| {},
            RETRY_BUDGET,
        )
        .expect("a comparison");
        assert_eq!(
            calls,
            vec![
                vec!["a".to_owned()],
                vec!["b".to_owned()],
                vec!["b".to_owned()],
            ]
        );
        assert_eq!(
            retry,
            Some(RetryReport {
                attempts: 2,
                phases: vec!["a".to_owned(), "b".to_owned()],
            })
        );
        assert!(comparison.phases.iter().all(|phase| !phase.regressed));
        assert_eq!(phases[0].p95_ns, 100_000.0);
        assert_eq!(phases[1].p95_ns, 100_000.0);
        assert_eq!(phases[2].p95_ns, 100_000.0);
    }

    #[test]
    fn retry_stops_when_the_budget_is_exhausted() {
        let baseline = baseline_for(&[("a", 100_000.0)]);
        let phases = vec![phase("a", 1_000_000.0)];
        let mut reruns = 0usize;
        let mut sleeps = 0usize;
        let (_, comparison, retry) = compare_with_retry(
            &tag(),
            phases,
            &baseline,
            &[],
            |_| {
                reruns += 1;
                Ok(vec![samples("a", 100_000)])
            },
            |_| sleeps += 1,
            Duration::ZERO,
        )
        .expect("a comparison");
        assert_eq!(reruns, 0);
        assert_eq!(sleeps, 0);
        assert_eq!(retry, None);
        assert!(comparison.phases[0].regressed);
    }

    #[test]
    fn retry_rejects_a_missing_phase() {
        let baseline = baseline_for(&[("a", 100_000.0), ("b", 100_000.0)]);
        let phases = vec![phase("a", 1_000_000.0), phase("b", 1_000_000.0)];
        let error = compare_with_retry(
            &tag(),
            phases,
            &baseline,
            &[],
            |_| Ok(vec![samples("a", 100_000)]),
            |_| {},
            RETRY_BUDGET,
        )
        .expect_err("a missing phase is an error");
        assert!(error.contains("phase b"), "{error}");
    }

    #[test]
    fn retry_rejects_an_unexpected_phase() {
        let baseline = baseline_for(&[("a", 100_000.0), ("b", 100_000.0)]);
        let phases = vec![phase("a", 1_000_000.0), phase("b", 100_000.0)];
        let error = compare_with_retry(
            &tag(),
            phases,
            &baseline,
            &[],
            |_| Ok(vec![samples("a", 100_000), samples("b", 100_000)]),
            |_| {},
            RETRY_BUDGET,
        )
        .expect_err("an unexpected phase is an error");
        assert!(error.contains("unexpected phase b"), "{error}");
    }

    #[test]
    fn cooldown_honours_a_non_negative_millisecond_override() {
        assert_eq!(cooldown_from_value(None), COOLDOWN);
        assert_eq!(cooldown_from_value(Some("0")), Duration::ZERO);
        assert_eq!(cooldown_from_value(Some("250")), Duration::from_millis(250));
        assert_eq!(cooldown_from_value(Some("")), COOLDOWN);
        assert_eq!(cooldown_from_value(Some("abc")), COOLDOWN);
        assert_eq!(cooldown_from_value(Some("-5")), COOLDOWN);
    }

    #[test]
    fn retry_keeps_the_calibrator_scale() {
        // The calibrator is the scale and is never compared or retried; the
        // retried phase is compared against the original scale.
        let baseline = baseline_for(&[("cal", 100_000.0), ("a", 100_000.0)]);
        let phases = vec![phase("cal", 200_000.0), phase("a", 800_000.0)];
        let mut calls: Vec<Vec<String>> = Vec::new();
        let (phases, comparison, retry) = compare_with_retry(
            &tag(),
            phases,
            &baseline,
            &["cal"],
            |names| {
                calls.push(names.iter().map(|name| (*name).to_owned()).collect());
                Ok(vec![samples("a", 200_000)])
            },
            |_| {},
            RETRY_BUDGET,
        )
        .expect("a comparison");
        assert_eq!(calls, vec![vec!["a".to_owned()]]);
        assert_eq!(comparison.scale, 2.0);
        assert_eq!(comparison.calibrator.as_deref(), Some("cal"));
        assert!(comparison.phases.iter().all(|phase| !phase.regressed));
        assert_eq!(phases[0].p95_ns, 200_000.0);
        assert_eq!(phases[1].p95_ns, 200_000.0);
        assert_eq!(
            retry,
            Some(RetryReport {
                attempts: 1,
                phases: vec!["a".to_owned()],
            })
        );
    }
}
