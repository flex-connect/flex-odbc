# CodeQL and Scorecard hygiene (Phase 12, tooling)

Plan task: `codeql-scorecard-hygiene`. Branch:
`feat/codeql-scorecard-hygiene`.

This is a **tooling** fixture, not an ODBC function capture. There is no ODBC
reference URL and no Reference digest is needed: the task extends the CodeQL
workflow to GitHub Actions workflows, records the static-analysis coverage
decision, and closes three deferred entries. There is no SQL Server scenario,
no `ScenarioDefinition`, no `REQUIRED_SCENARIOS` change, no baseline JSON, no
`PENDING_REPLAY` work, and no new ODBC deviation entry in `docs/archive/deferred.md`.
Nothing under `sdk/`, `proto/`, `samples/`, `test-data/`,
`tools/sqlserver-baseline/`, or `scripts/` changes. The tester changes only
this spec; the coder implements `.github/workflows/codeql.yml`, the new
`docs/developer/static-analysis.md`, the doc updates, and the deferred-log
changes named below. The fixture commit is the spec only; the red state is
that `.github/workflows/codeql.yml` has no `analyze-actions` job,
`docs/developer/static-analysis.md` does not exist, the CI docs still say
Rust-only, and the three deferred entries are still open. The coder makes the
acceptance checks green.

## Scope

| Area | Files |
|---|---|
| Workflow | `.github/workflows/codeql.yml` |
| Decision doc | `docs/developer/static-analysis.md` (new) |
| Docs | `DEVELOPMENT.md`, `BUILD.md`, `docs/developer/security-review.md`, `README.md` |
| Deferred log | `docs/archive/deferred.md`, `docs/archive/deferred/open.md`, `docs/archive/deferred/archive/2026-12.md` |
| Spec | `docs/test-specs/phase-12/codeql-scorecard-hygiene.md` (this file) |

Out of scope:

- No change to `sdk/`, `proto/`, `samples/`, `test-data/`,
  `tools/sqlserver-baseline/`, or `scripts/`. No new script is added.
- No change to `.github/workflows/ci.yml`, `scorecard.yml`, or any other
  workflow. No change to `.github/dependabot.yml` or any Actions allowlist.
- No change to `docs/archive/roadmap.md` (the architect updates the Phase 12 ledger
  row) or to `docs/developer/queue-lanes.md`.
- No change to `.claude/` (agent instructions or rules).
- No change to `docs/README.md`; the README index update is the root
  `README.md` only.
- No new deferred entry. `docs/archive/deferred.md` changes only the open-item count;
  the archive index row (`381` items) is unchanged.

## Workflow contract: `.github/workflows/codeql.yml`

### Unchanged parts

Keep everything except the header comment and the added job:

- `name: CodeQL` and the `run-name:` line unchanged.
- Workflow-level `on:` triggers unchanged: `pull_request` and `push` to
  `main` with `paths-ignore` (`**.md`, `docs/**`, `test-data/**`,
  `tools/client-simulator/power-bi/**`), `schedule` (`47 4 * * 1`), and
  `workflow_dispatch`. In particular, `.github/workflows/**` is **not** in
  `paths-ignore`, so a workflow change triggers both jobs on a pull request
  and on a push to `main` (and the weekly/manual runs still cover unchanged
  code).
- Workflow-level `permissions: contents: read` and `concurrency`
  (`group: ${{ github.workflow }}-${{ github.ref }}`,
  `cancel-in-progress: true`) unchanged.
- The existing `analyze` job is unchanged: id `analyze`, `name: Analyze Rust`,
  `runs-on: windows-latest`, `timeout-minutes: 60`, job permissions
  `contents: read` and `security-events: write`, and its three steps:
  `actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7` with
  `persist-credentials: false`,
  `github/codeql-action/init@536ab0cf61cdc964bbc218ac93b5274e7c297b2c # v4`
  with `languages: rust` and `build-mode: none`, and
  `github/codeql-action/analyze@536ab0cf61cdc964bbc218ac93b5274e7c297b2c # v4`.
  The check name `Analyze Rust` is referenced by `docs/developer/queue-lanes.md` and
  checked by `scripts/check-agent-docs.ps1`; do not rename the job id or its
  `name:`.

### New job: `analyze-actions`

Add a second job under `jobs:` (after `analyze`):

| Field | Value |
|---|---|
| job id | `analyze-actions` |
| `name` | `Analyze Actions` |
| `runs-on` | `ubuntu-latest` |
| `timeout-minutes` | `15` |
| job `permissions` | `contents: read`, `security-events: write` |

Steps, in order:

1. `actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7` with
   `persist-credentials: false`.
2. `github/codeql-action/init@536ab0cf61cdc964bbc218ac93b5274e7c297b2c # v4`
   with `languages: actions` and **no `build-mode` input** (actions analysis
   is buildless; omit `build-mode`, unlike the Rust job's
   `build-mode: none`).
3. `github/codeql-action/analyze@536ab0cf61cdc964bbc218ac93b5274e7c297b2c # v4`.

- Step display `name:` labels are not pinned; using `Initialize CodeQL` and
  `Analyze` matches the Rust job.
- No `actions/cache`, no setup steps, no `env`, and no other action. No new
  third-party action is introduced and no existing pin changes; the action set
  stays `actions/checkout`, `github/codeql-action/init`,
  `github/codeql-action/analyze` (the two new jobs' actions are already
  pinned in the file).

### Header comment

Replace the header comment block (above `on:`) with one that states:

- CodeQL analyzes the Rust workspace and the GitHub Actions workflows; both
  are buildless (Rust uses `build-mode: none`; actions analysis is buildless
  with no `build-mode` input).
- C# (`samples/csharp-sample/`, `tools/sqlserver-baseline/`) and Java
  (`samples/java-sample/`) are intentionally not analyzed.
- GitHub Code Quality stays off.
- Points at `docs/developer/static-analysis.md` for the coverage decision.
- Keep the existing points that still hold: runs on pull requests and pushes
  to `main` that change anything the analysis can see, plus weekly for updated
  query packs; the checks are not required, so skipping a documentation-only
  change never blocks a merge; distinguish the run from other workflows on the
  same commit (the `run-name:` rationale may stay as a separate comment).

## Decision doc: `docs/developer/static-analysis.md`

New file. It records the static-analysis coverage decision and must contain
these facts:

- **CodeQL coverage.** CodeQL analyzes Rust (`analyze` job, `Analyze Rust`,
  `build-mode: none`) and GitHub Actions workflows (`analyze-actions` job,
  `Analyze Actions`, buildless with no `build-mode` input). Both run on pull
  requests and pushes to `main` outside `paths-ignore`, weekly, and on manual
  dispatch, and upload SARIF to code scanning; neither is a required check.
  `.github/workflows/**` is not in `paths-ignore`, so workflow changes trigger
  both jobs.
- **C#/Java intentionally out of scope.** C# (`samples/csharp-sample/`,
  `tools/sqlserver-baseline/`) and Java (`samples/java-sample/`) are sample
  and baseline-tooling code, not the shipped driver; they are intentionally
  not analyzed. Revisit when a sample ships as a supported implementation, a
  C#/Java security issue appears, or CI has budget for a compiled-language
  CodeQL build.
- **GitHub Code Quality intentionally off.** It does not cover Rust and adds a
  product and a bill.
- **Scorecard scope.** The `Scorecard` workflow
  (`.github/workflows/scorecard.yml`) scores repository and supply-chain
  practices, not source code: it runs on pushes to `main`, weekly, on
  branch-protection changes, and manual dispatch, uploads its SARIF to code
  scanning, and publishes the score to the public OpenSSF API backing the
  README badge.
- **Security-Policy check.** `SECURITY.md` at the repository root contains
  linked URLs (the private advisory submission form
  `https://github.com/flex-connect/flex-odbc/security/advisories/new` and the
  published advisories list
  `https://github.com/flex-connect/flex-odbc/security/advisories`), and the
  README links `SECURITY.md`, so the repository Security > Policy page reads
  it automatically; the Scorecard `SecurityPolicyID` check passes on the next
  run (the linked URLs landed in #447).
- **CII-Best-Practices check.** The README links the OpenSSF Best Practices
  badge for project 18024 (`https://www.bestpractices.dev/projects/18024`)
  since #450; completing the bestpractices.dev self-assessment is external
  maintainer work.
- Link back to `DEVELOPMENT.md`, `BUILD.md`, and `docs/developer/security-review.md`.

## Docs updates

- **`DEVELOPMENT.md`** (CodeQL/Scorecard paragraph, around lines 1100-1107):
  describe CodeQL as covering Rust and GitHub Actions workflows buildlessly
  (not "Rust `CodeQL` ... analyzes buildlessly (`build-mode: none`)" only),
  keep the pull-request/push/weekly/not-a-required-check facts, keep the
  Scorecard sentence, and link `docs/developer/static-analysis.md` for the
  coverage decision.
- **`BUILD.md`** (around lines 695-699): update "The Rust CodeQL workflow
  analyzes buildlessly (`build-mode: none`) ..." to say CodeQL analyzes Rust
  (`build-mode: none`) and GitHub Actions workflows (buildless), keep the
  trigger and not-a-required-check facts and the `paths-ignore` note, and link
  `docs/developer/static-analysis.md`.
- **`docs/developer/security-review.md`** (around lines 55-57): update "The CodeQL
  workflow analyzes Rust buildlessly (`build-mode: none`) ... see
  `docs/archive/deferred.md`." to describe Rust and GitHub Actions coverage and link
  `docs/developer/static-analysis.md` (the "see `docs/archive/deferred.md`" pointer is
  stale because the coverage item is closed).
- **`README.md`** (developer documentation list, around lines 132-138): add a
  bullet for `docs/developer/static-analysis.md` in the same list style as the
  surrounding `docs/developer/*` bullets, for example:
  `- [docs/developer/static-analysis.md](./docs/developer/static-analysis.md) — static-analysis coverage: CodeQL (Rust and GitHub Actions), Scorecard scope, and the intentional C#/Java and Code Quality gaps.`
  The link target must be `./docs/developer/static-analysis.md`.

## Deferred log

Follow `docs/archive/deferred.md` ("How to record an item"): closing a linked task's
items happens in the same PR that completes the task.

- **`docs/archive/deferred/open.md`**: remove these three entries (heading and
  bullets, with their surrounding blank-line spacing) and nothing else:
  - `DEF-2026-12-19-static-analysis-coverage-codeql-rust-only`
  - `DEF-2026-12-11-scorecard-securitypolicyid-policy-detect`
  - `DEF-2026-12-11-scorecard-ciibestpracticesid-no-openssf`
  Every other entry, heading, and line stays unchanged.
- **`docs/archive/deferred/archive/2026-12.md`**: for each of the three headings,
  change the trailing state `— open` to
  `— resolved (2026-12-22, codeql-scorecard-hygiene)` and append a
  `- Resolved:` bullet at the end of that entry (before the next `###`
  heading), keeping the rest of the entry unchanged:
  - `DEF-2026-12-19-static-analysis-coverage-codeql-rust-only` — evidence:
    added the `actions` CodeQL job (`analyze-actions` / `Analyze Actions`) and
    documented the C#/Java and GitHub Code Quality decision in
    `docs/developer/static-analysis.md`.
  - `DEF-2026-12-11-scorecard-securitypolicyid-policy-detect` — evidence:
    `SECURITY.md` contains linked URLs since #447 and the README links it, so
    the Scorecard Security-Policy check passes on the next run.
  - `DEF-2026-12-11-scorecard-ciibestpracticesid-no-openssf` — evidence: the
    README links the OpenSSF Best Practices badge for project 18024 since
    #450, with the questionnaire completion external to the repository.
- **`docs/archive/deferred.md`**: change `Open items: 64` to `Open items: 61`. No
  other count changes (`| 2026-12 | ... | 381 |` is unchanged).

## Acceptance

From the repository root in PowerShell 7:

```powershell
.\scripts\check-backlog.ps1 -SkipQueue
.\scripts\check-agent-docs.ps1
.\scripts\gate.ps1
python -c "import yaml, sys; yaml.safe_load(open(sys.argv[1], encoding='utf-8'))" .github/workflows/codeql.yml
```

- `.\scripts\check-backlog.ps1 -SkipQueue` must pass: `docs/archive/deferred.md`
  reports 61 open items matching `docs/archive/deferred/open.md`, no open item is
  already resolved in the archive, and no open DEF id is duplicated. The three
  closed ids must be absent from `docs/archive/deferred/open.md` and present with
  `— resolved (2026-12-22, codeql-scorecard-hygiene)` and a `- Resolved:`
  line in `docs/archive/deferred/archive/2026-12.md`.
- `.\scripts\check-agent-docs.ps1` must pass (the quoted CI job name
  `Analyze Rust` still resolves to the `analyze` job in
  `.github/workflows/codeql.yml`).
- `.\scripts\gate.ps1` must pass. The change touches `.github/*`, which
  `gate.ps1` treats as code (not docs-only), so the full gate runs: audit
  deliverables, ADR grill, agent docs, docs export surface, secret scan, Rust
  line budget, `cargo fmt --all -- --check`, `cargo clippy --workspace
  --all-targets --exclude flex-odbc-perf -- -D warnings`, and
  `.\scripts\test.ps1 -Parallel`. If the local `main` ref is stale, pass
  `-Base origin/main`.
- The YAML parse check must parse `.github/workflows/codeql.yml` without
  error. If PyYAML is unavailable, use any available YAML parser; the check is
  that the file parses as YAML.
- Structural checks on `.github/workflows/codeql.yml` (the coder verifies,
  the reviewer re-checks):
  - `jobs:` has exactly two jobs, ids `analyze` and `analyze-actions`;
    `analyze` keeps `name: Analyze Rust`, `runs-on: windows-latest`,
    `timeout-minutes: 60`, permissions `contents: read` and
    `security-events: write`, and its checkout/init/analyze steps with
    `languages: rust` and `build-mode: none` unchanged.
  - `analyze-actions` has `name: Analyze Actions`, `runs-on: ubuntu-latest`,
    `timeout-minutes: 15`, permissions `contents: read` and
    `security-events: write`; steps are checkout with
    `persist-credentials: false`, init with `languages: actions` and no
    `build-mode` input, and analyze, using the exact pinned SHAs
    `3d3c42e5aac5ba805825da76410c181273ba90b1 # v7` and
    `536ab0cf61cdc964bbc218ac93b5274e7c297b2c # v4`.
  - Workflow triggers, `paths-ignore`, workflow `permissions`, and
    `concurrency` are unchanged; no new action is referenced.
  - The header comment covers Rust + Actions buildless coverage, the C#/Java
    exclusion, GitHub Code Quality off, and points at
    `docs/developer/static-analysis.md`.
- Docs checks: `docs/developer/static-analysis.md` exists and states the
  coverage decision, revisit triggers, Code Quality rationale, Scorecard
  scope, Security-Policy evidence, and CII-Best-Practices evidence above;
  `DEVELOPMENT.md`, `BUILD.md`, and `docs/developer/security-review.md` describe Rust +
  Actions coverage and link it; `README.md` lists
  `./docs/developer/static-analysis.md` in its developer documentation list.
- Diff scope: the coder's diff touches only the nine files in the Scope table
  (plus this spec in the tester's fixture commit). No other file changes.

Red state (fixture commit): only this spec exists;
`.github/workflows/codeql.yml` has no `analyze-actions` job,
`docs/developer/static-analysis.md` is absent, the CI docs still describe
Rust-only CodeQL, and the three deferred entries are open. The structural
checks, docs checks, and `check-backlog.ps1 -SkipQueue` (after the task is
marked done, the open items naming only a done task fail) are red; the YAML
parse check is green (the current file parses). Green state (after
implementation): all acceptance checks pass.

## Replay plan

- No `ScenarioDefinition`, no `REQUIRED_SCENARIOS` entry, and no
  `PENDING_REPLAY` entry is added or removed: there is no captured ODBC
  behavior in this task.
- Classification: not applicable to tooling. Every check is a host-only
  tooling fixture (`replay: none`, `portability: host`). No SQL Server capture,
  no baseline JSON, and no new ODBC deviation entry in `docs/archive/deferred.md`.
- Behavior regression is frozen by the existing suites in `gate.ps1`, which
  must stay green.

Per-check outcome:

| Check | Classification | Fixture commit (red) | After implementation |
|---|---|---|---|
| `check-backlog.ps1 -SkipQueue` | host-only tooling | green (entries still open) | **green** (3 entries closed, count 61) |
| `check-agent-docs.ps1` | host-only tooling | green | **green** (`Analyze Rust` still exists) |
| `gate.ps1` | host-only tooling | green (docs-only spec) | **green** (full gate) |
| YAML parse of `.github/workflows/codeql.yml` | host-only tooling | green | **green** |
| Workflow structural contract (two jobs, pins, no build-mode on actions, header comment) | host-only tooling | red (no `analyze-actions`) | **green** (reviewer verifies) |
| Docs content (`static-analysis.md`, CI docs, README list) | host-only tooling | red (doc absent, stale wording) | **green** (reviewer verifies) |
| Deferred log (3 removed from `open.md`, archive resolved lines, count 61) | host-only tooling | red (entries open) | **green** |
| Scorecard `SecurityPolicyID` / `CIIBestPracticesID` checks | external service | red (prior alert state) | **green** on the next Scorecard run after merge (external, not run in the fixture commit) |

## Conflicts / pending

- The task brief cites the README developer documentation list as "around
  lines 132-138"; in this checkout lines 132-138 are the
  `docs/developer/*` list under "Sidecar implementers (build your own
  driver)", and the "Contributors (develop this repository)" list is lines
  142-149. This spec pins the new `docs/developer/static-analysis.md` bullet
  in the `docs/developer/*` list (after the
  `power-bi-connector-oauth-discovery.md` bullet, line 138), which is the list
  the cited line range names.
- No ODBC capture or host behavior is involved; no `PENDING_REPLAY` entry and
  no new deferred item.
