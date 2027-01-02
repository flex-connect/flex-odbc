---
id: CI029-ci-speedup-lint-warmup
kind: issue
state: resolved
status_text: resolved (2027-01-02, PR #1244)
title: CI speedup: move lint into a dedicated Lint job and restore full perf warm-up
date: 2027-01-02
track: ci
priority: medium
effort: M
rationale: Build (debug) and Installer build installed rustfmt and clippy and ran formatting and lint steps, coupling lint feedback to the builds; perf warm-up children shortened their workload, so measured runs were not fully warmed.
evidence: `.github/workflows/ci.yml` (`build_debug`, `installer_build`, `lint`, `perf`), `.github/actions/install-rust/action.yml`, `.github/actions/cargo-cache/action.yml`, `tools/perf/src/lib.rs`, `scripts/gate.ps1`, `docs/test-specs/phase-0/{ci-workflow-dedup-cleanup,perf-local,perf-mock}.md`, `docs/adr/0016-performance-benchmarking.md`.
action: add a `lint` job with a restore-only debug cargo cache and workspace/custom-action fmt and clippy; drop lint steps and rustfmt/clippy components from build jobs; restore the full warm-up child workload with position-aware flag stripping; update gate self-tests, specs, the ADR amendment, and tracking.
source: operator note (2027-01-01)
updated: 2027-01-02
---

- Function: ci
- Found by: operator, reviewing CI job layout and perf warm-up behavior
- Observed: `build_debug` and `installer_build` installed `rustfmt`/`clippy` and ran formatting and lint steps, so lint feedback waited on the build jobs; `warmup_args` replaced the mock and local warm-up workloads with `--skip-lob --scan-rows 1000 --iterations 1 --warmup 0`, so measurement followed a cheaper workload than the recorded run.
- Expected: a dedicated `Lint` job runs workspace and custom-action fmt and clippy with a restore-only debug cargo cache; build jobs install only the minimal toolchain and run no lint steps; the perf warm-up child runs the full recorded workload with only `--out`, `--compare`, `--enforce`, and `--require-match` stripped.
- Needed: add the `lint` job and remove lint steps/components from `build_debug` and `installer_build`; rewrite `warmup_args` to be position-aware and preserve all other flags; update gate self-tests, specs, ADR 0016, performance audit notes, and tracking.
- Resolved (2027-01-02): `lint` (`Lint`) needs `changes`, runs on `windows-latest` with `timeout-minutes: 30` for cold-cache clippy, installs `rustfmt, clippy`, restores only the debug cargo cache, and runs workspace and custom-action fmt and clippy; `build_debug` and `installer_build` no longer install those components or run lint steps; `warmup_args` preserves the recorded workload and strips only `--out`, `--compare`, `--enforce`, and `--require-match` without stripping flag-like values; gate self-tests, specs, ADR 0016/grill notes, and performance audit notes updated. The perf job keeps `timeout-minutes: 45`; full warm-up roughly doubles benchmark work from about 54 s, still well inside the timeout.
- Operator step: add `Lint` to the branch-protection required status checks on `main`.
- PR: #1244
