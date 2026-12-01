# Environment handoff

**How to use this file:** start a new session and say
“Read `docs/handoff.md` and follow it.” This file is not auto-loaded like
`CLAUDE.md`; name it explicitly in the first message.

**Repo:** `C:\Users\xsgao\repos\flex-connect\flex-odbc`
**Branch:** `main` (start at or after commit `87f9b43`)

The immediate goal is **not** to implement ODBC functions. It is to finish and
validate the environment/infrastructure that lets a driver agent implement them
one by one. Treat this as an architecture/infrastructure review first.

## Read first

- `CLAUDE.md` — roles, spec precedence, ODBC 3.5 target, invariants, guardrails
- `docs/roadmap.md` — D1–D16, phases, orchestration protocol, ledger
- `docs/adr/0001-sidecar-per-environment.md`
- `docs/adr/0002-ipc-concurrency-cancellation.md`
- `docs/deferred.md`
- `.claude/skills/odbc-test-author/SKILL.md`
- `.claude/agents/odbc-tester.md`, `odbc-coder.md`, `odbc-reviewer.md`
- `tools/sqlserver-baseline/README.md`
- `test-harness/README.md`
- `DEVELOPMENT.md` — test tiers, counts, test-first rules

## Current state to verify (do not assume it is correct)

- `main` is at `87f9b43` or later; the working tree is clean; the recent PRs are
  merged.
- Proto is a flat domain set under `proto/` (`driver.proto` envelope plus
  `env`, `connection`, `statement`, `result`, `row`); a pinned-bytes wire test
  exists.
- Conformance tests are `connection_lifecycle` and `transport_failures`; the
  `lifecycle_teardown` race test and the `Lifecycle` guard were removed. Parent
  teardown relies on the Driver Manager; the assumption and the future close
  marker are in `docs/deferred.md`.
- Test-first workflow, spec precedence, and the ODBC 3.5 target are in
  `CLAUDE.md`; roadmap D16 and the tester → coder → reviewer orchestration are
  in `docs/roadmap.md`.
- The `odbc-test-author` skill and the `odbc-tester`, `odbc-coder`, and
  `odbc-reviewer` agents are committed under `.claude/`.
- SQL Server baselines: 50 function scenarios in
  `test-harness/data/expected/function-baselines.json` and three query
  fixtures; `tools/sqlserver-baseline` owns capture.
- There is no `.claude/settings.json`; subagent `Bash`/`PowerShell`/`dotnet`
  calls will prompt.
- CI does not run SQL Server; the checked-in baselines are the CI oracle.
- Issues #1 (timeouts/cancel) and #22 (idle sidecar) track deferred work.

## What to review

1. **Agent roles and permissions:** can the tester capture and edit scenarios,
   the coder implement, and the reviewer stay read-only? Are the tool lists and
   worktree-isolation instructions sufficient and safe?
2. **Test-first handoff:** is the tester → coder → reviewer sequence executable
   without chat context? What is missing from the skill or roadmap?
3. **Replay gap:** the matcher exists, but `DriverApi` has no statement methods
   and there is no replay engine. How should the environment close that gap
   before per-function implementation?
4. **PR cadence:** D2 says one PR per phase, but the goal is one function at a
   time. Recommend the exact branch/commit/PR rule.
5. **Baseline coverage:** Phases 3–5 (parameters, catalog/info,
   attributes/wide) have no captured scenarios. How should the tester extend the
   catalog before implementation?
6. **Issue/conflict workflow:** where do spec-vs-capture conflicts and deferred
   findings go, and who files them?
7. **Smoke test:** confirm the skill and agents load in this session and
   describe what each can actually do.

## Output

- A concise summary of the current environment (5–10 bullets).
- A gap list with severity, file references, and why each gap matters.
- A recommended environment-completion plan with explicit decisions and open
  questions.
- Use `AskUserQuestion` only for decisions that are genuinely the user’s; make a
  recommendation otherwise.
- **Do not modify code, commit, push, open PRs, or merge. Read-only until the
  user approves a plan.**
- Do not re-open settled decisions (flat proto split, spec precedence,
  pipe-only transport, lifecycle-guard removal) unless you find a concrete
  inconsistency.

## First actions

1. `git status -sb` and `git log --oneline -5`.
2. List `.claude/` and read the skill and agents.
3. Read the roadmap’s orchestration section and the test-first rules.
4. Summarize the environment, then list gaps.

After the environment review is approved, the first implementation pilot should
be `SQLAllocStmt` test-first against the captured `alloc_stmt_*` scenarios; do
not start it until the user says so.
