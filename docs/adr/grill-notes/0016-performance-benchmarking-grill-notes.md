# ADR 0016 grill notes

Review record, not normative. The durable decisions belong in the ADR.

Date: 2026-12-24. Scope: design only; no implementation was assessed.

This grill covers the in-place amendment to
[0016](../0016-performance-benchmarking.md) §4, §5, and §8 (owner decision
2026-12-24): the machine-tag identity keys (`commit`, `dll_sha256`,
`jar_sha256`) are provenance only for **both** absolute and normalized
comparisons, `cpu` is also always ignored, and the Stage 2 CI perf wiring is
recorded. The amendment was directed by the task brief
`perf-ci-stage2-enforce`; the matching rule still requires every non-provenance
key.

Amendment record (2026-12-29): the owner accepted testing finding TST006 in
`docs/testing/agreed-findings.md`, which amended §1 and §6 in place:
`scripts/gate.ps1` and the CI `Build (debug)` job's clippy pass include
`flex-odbc-perf`, and the CI `Perf tests` job runs
`cargo test -p flex-odbc-perf -- --test-threads=1`. No new grill was run; the
amendment was directed by the owner-accepted TST006 finding. Superseded
2027-01-02: the clippy pass moved from `Build (debug)` to the dedicated `Lint`
job (see the 2027-01-02 amendment record below).

Amendment record (2026-12-31): the owner promoted the CI `perf` job to a
required check (Stage 3, `CI024-perf-ci-stage2-compare-enforce`),
resolving G15; §5 and §8 were amended in place. No new grill was run.

Amendment record (2027-01-01): CI speedup step 1 records in §5 how the CI
`perf` job obtains the benchmark tool — `Build (release)` uploads the
`flex-odbc-perf-release` artifact and the `perf` job downloads it (keeping
`Install Rust` and dropping the release cargo cache) — plus the
`build-sdk.ps1 -SkipSample` call and the `scripts/perf.ps1` missing-path
fail-fast. No decision changed and no new grill was run.

Amendment record (2027-01-02): CI speedup lint moved workspace and custom-action
formatting and clippy from `Build (debug)` and `installer_build` into the
dedicated `Lint` job, and restored the warm-up child to the recorded workload
arguments (stripping only `--out`, `--compare`, `--enforce`, and
`--require-match`). §1 and §6 now name the `Lint` job's clippy pass and §5
records the supersession. No decision changed and no new grill was run.

## Method

Three independent read-only reviewers, one per lens:

- reference — checked the amendment against the cited sources (the ODBC
  reference where relevant, ADR 0016's decisions, `agreed-findings.md`, the
  perf test specs, and the code and workflows).
- code-impact — traced the rule through `tools/perf/src/report.rs`,
  `machine.rs`, `local_acceptance.rs`, `release_baselines.rs`, the baselines,
  and both workflows.
- adversarial — attacked the gate's strength, the Stage 3 evidence rule, and
  the tolerance-tightening rule.

One counter-round; the architect resolved every challenge.

## Outcome

18 challenges: 16 resolved, 2 partial, 0 open.

## Challenges

| ID | Lens | Challenge | Resolution | Amendment |
|---|---|---|---|---|
| G1 | all | The amendment says `dll_sha256`/`jar_sha256` are ignored in every comparison, but the code still matches them in absolute comparisons and its tests assert a mismatch (`report.rs:257,267,462-471,1805-1812`; `machine.rs:537-547`). | resolved — the implementation commit folds both digests into `ALWAYS_UNMATCHED_TAG_KEYS`, removes `NORMALIZED_UNMATCHED_TAG_KEYS` and the now-unused `normalized` parameter, and updates the tests; the ADR records the amendment as implemented by task `perf-ci-stage2-enforce`, not already landed on `main`. | §4/§5/§8 amendment; `report.rs` and tests in the implementation commit |
| G2 | reference/adversarial | The header `Grill:` line links to `0016-performance-benchmarking-grill-notes.md`, which does not exist; `check-adr-grill.ps1` rejects a link not in `docs/adr/`. | resolved — this notes file is written from the grill. | header `Grill:` line; this file |
| G3 | reference/adversarial | `.claude/rules/adr-process.md` says a changed decision is a new ADR that supersedes the old one, not an in-place rewrite; this amendment changes §4's matching rule. | partial — the task brief explicitly directs an in-place amendment of ADR 0016 §4/§5/§8 with an adr-grill; the matching rule still requires every non-provenance key, and only the four provenance keys are excluded. A future reversal is a new ADR. | header `Amends:` line; this file |
| G4 | reference/code-impact/adversarial | `agreed-findings.md` PRF003 still says the identity keys are compared like every other tag key, and the perf specs still say absolute comparisons require `dll_sha256`/`jar_sha256`. | resolved — the tester updates `agreed-findings.md` and the perf specs in the fixture commit before the coder. | `docs/performance/agreed-findings.md`; `perf-local.md`, `perf-dm-nightly.md`, `perf-mock.md`, `java-sidecar-perf-target.md` |
| G5 | reference/adversarial | §4's list of keys the absolute `--local` comparison matches omits `os`, `arch`, `cargo_profile`, `target`, `transport`, `sidecar`, `dm_version`, and `driver_registered`. | resolved — §4 says every tag key except the four provenance keys. | §4 machine-tag paragraph |
| G6 | reference | §4 says the nightly Driver Manager comparison is normalized by the target's `env.parallel` phase, but the calibrator is `mock.calibrate.cpu`/`sidecar.calibrate.cpu` with `env.parallel` only as a legacy fallback. | resolved — §4 names the calibrator phases with `env.parallel` as the legacy fallback. | §4 first paragraph |
| G7 | reference | §5 calls the nightly job `0-perf-dm`, a queued task id, not the workflow job id/name. | resolved — §5 names `perf_dm_nightly` ("Performance benchmark (nightly)"). | §5 |
| G8 | reference | The header lacks the `Related` and `Amends` bullets `adr-process.md` requires. | resolved — the header adds `Related` and `Amends` bullets. | ADR header |
| G9 | code-impact | Three unit tests assert the old absolute-digest mismatch and will fail once the rule is implemented (`symmetric_tag_match`, `normalized_ignores_identity_keys`, `artifact_digest_presence_and_comparison`). | resolved — all three are updated to assert `matched == true` for changed or absent digests in absolute comparisons. | `report.rs`, `machine.rs` tests |
| G10 | code-impact | The test specs still state absolute comparisons require `dll_sha256`/`jar_sha256`; the fixture commit must precede implementation. | resolved — the tester updates the four perf specs in the fixture commit before the coder. | `perf-local.md`, `perf-dm-nightly.md`, `perf-mock.md`, `java-sidecar-perf-target.md` |
| G11 | code-impact/adversarial | §4's machine-tag paragraph still says only a normalized comparison skips the CPU model; §4 contradicts itself and "compared only on a matching tag" is stale. | resolved — the paragraph is rewritten to say `cpu`, `commit`, `dll_sha256`, and `jar_sha256` are ignored in every comparison, and the later wording is clarified. | §4 machine-tag and checked-in-baselines paragraphs |
| G12 | code-impact/adversarial | The identity-keys amendment is a no-op for the per-push CI runs it cites: `--local` carries no digests and `--target mock --dll` is normalized and already ignores them. | resolved — §4/§8 reworded as a general consistency rule for absolute comparisons (a manual `--dll`/`--dm` run or a future absolute target); the unsupported "artifact build ... mismatch" rationale is removed. | §4 identity-keys amendment; §8 Stage 2 |
| G13 | code-impact | `release_baselines.rs` pins `mock-release.json`'s `dll_sha256` as a required 64-hex field without noting it is provenance-only. | resolved — the coder adds a provenance-only comment in the test. | `tools/perf/tests/release_baselines.rs` |
| G14 | adversarial | Ignoring `dll_sha256`/`jar_sha256` in absolute comparisons removes the only artifact-build pin; `cargo_profile` is the perf tool's profile, not the DLL build. | partial — the owner decision 2026-12-24 is explicit that the identity keys are provenance-only for both absolute and normalized comparisons. The ADR records the `cargo_profile` caveat and that artifact-build pinning would need a separate matched key (for example `dll_build`) as a future decision. | §4 identity-keys amendment |
| G15 | adversarial | The Stage 3 evidence rule is unverifiable: the tag records no runner image (`os_build`/`cpu` only, and `cpu` is ignored), and with only `local.info` gated at 200% tolerance green runs do not show the gate catches regressions. | resolved — owner decision 2026-12-31: the job is promoted to a required check; the machine tag keeps `os_build`/`cpu` (no runner-image key added) and no demonstrated regression catch is required. | §5, §8 Stage 3; `CI024-perf-ci-stage2-compare-enforce` |
| G16 | adversarial | §4's tolerance-tightening rule ("once at least a dozen matched machine-tag runs exist") conflicts with ignoring `cpu`: matched runs now span CPU models whose p95s differ up to 1.7x. | resolved — §4 says tightening uses runs that share the recorded `cpu` model (or the cross-model spread, whichever is larger). | §4 tolerance paragraph |
| G17 | adversarial | On a push to a non-main branch, `git merge-base HEAD origin/main` is the fork point, so a stale branch compares against an old baseline and the exit-4 message ("refresh the baseline") misdirects. | resolved — the merge-base baseline is intentional (never the PR's own update); the exit-4 message is reworded to update the branch to the current `origin/main` baseline or refresh the baseline. | `ci.yml` exit-4 messages; §8 Baseline updates |
| G18 | adversarial | The DEF entry and specs still say only `commit` and `cpu` are ignored; none records the identity-keys decision. | resolved — the DEF entry and specs are updated in the fixture commit. | `docs/deferred/open.md`, `docs/deferred/archive/2026-12.md`, `docs/deferred/backlog-audit.md`, `docs/performance/agreed-findings.md` |

## Owner questions

- G15: resolved 2026-12-31 — the owner promoted the job to a required check
  without adding a runner-image tag key or requiring a demonstrated regression
  catch.
