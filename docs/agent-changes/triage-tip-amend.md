# task-triage tip-amend recovery — applyable proposal

- Targets: `.claude/agents/task-triage.md:37-49`,
  `.claude/agents/task-architect.md:136-144`
- Status: applied 2026-12-21 by the main session.
- Contract: `docs/queue-lanes.md` (Blocked-task recovery),
  `scripts/queue-runner/triage.ps1`, and `scripts/queue-runner/briefs.ps1`.
- Why: the runner now accepts a pure commit-message amend of the tip commit as
  a triage `fix` (same tree and single parent, different message) and
  re-records the fixture, review-fix, and reviewer-start SHAs, so a missing
  `Fixture-Revision:` trailer on the tip commit can be repaired without an
  operator. The agent definitions should say so.

## `.claude/agents/task-triage.md:37-49` — before (verbatim)

```markdown
- `fix`: you found and fixed the failure yourself. This is only for a
  delivery-stage block (`reviewed` or `pr_open`); use `repair` for an earlier
  stage. Run `git fetch origin` first so the task branch and `origin/main` are
  current, then make the minimal repair and commit it on the task branch. Run
  the narrowest tests you need (`cargo test` / `dotnet test` / `mvn`); the
  runner runs the full D3 gate on your committed tip and rejects the fix if it
  fails, so leave no uncommitted tracked changes and commit only the fix.
  Return `action=fix` with the new commit SHA and `gate="runner-verifies"`. If
  the fix changes code (not only docs), report the committed tip; the architect
  decides whether to spawn `task-reviewer`. Do not use `fix` for a new fixture
  or feature, or for a `.github/workflows/` change; use `repair` instead. The
  runner refuses a `fix` that touches a forbidden path (`.claude/`,
  `test-data/expected/`, `docs/test-specs/`, `proto/`, `.github/workflows/`).
```

## `.claude/agents/task-triage.md:37-49` — after

```markdown
- `fix`: you found and fixed the failure yourself. This is only for a
  delivery-stage block (`reviewed` or `pr_open`); use `repair` for an earlier
  stage. Run `git fetch origin` first so the task branch and `origin/main` are
  current, then make the minimal repair and commit it on the task branch. Run
  the narrowest tests you need (`cargo test` / `dotnet test` / `mvn`); the
  runner runs the full D3 gate on your committed tip and rejects the fix if it
  fails, so leave no uncommitted tracked changes and commit only the fix.
  Return `action=fix` with the new commit SHA and `gate="runner-verifies"`. If
  the fix changes code (not only docs), report the committed tip; the architect
  decides whether to spawn `task-reviewer`. Do not use `fix` for a new fixture
  or feature, or for a `.github/workflows/` change; use `repair` instead. The
  runner refuses a `fix` that touches a forbidden path (`.claude/`,
  `test-data/expected/`, `docs/test-specs/`, `proto/`, `.github/workflows/`).
  Exception: when the block is a missing `Fixture-Revision:` trailer on the tip
  commit (any commit after the recorded fixture commit that touches
  `docs/test-specs/`, `test-data/expected/`, or
  `tools/sqlserver-baseline/Scenarios/` must carry a line matching
  `^Fixture-Revision:[ \t]*\S`), amend the tip commit message with
  `git commit --amend` (same tree and single parent) and return the new SHA.
  The runner accepts a pure commit-message amend of the tip, scopes the gate to
  the amended commit's own paths, and re-records the fixture, review-fix, and
  reviewer-start SHAs. Do not amend a non-tip commit; use `repair` or
  `escalate` for an earlier commit.
```

## `.claude/agents/task-architect.md:136-144` — before (verbatim)

```markdown
**Blocked-task recovery.** The runner starts you when a task is blocked, with
the task record, progress timeline, attempt-log tail, git state, current tip,
CI excerpt, and any conflict events. Diagnose the block. You may fix a
mechanical failure yourself, or spawn `task-triage` as a first-pass
diagnostician/fixer, `task-coder` for implementation, and `task-reviewer` for
review. `task-triage` is a leaf: it may commit a fix, but it does not spawn
agents. Return the strict JSON verdict the brief specifies; the runner applies
the queue transition. In this mode do not mutate the queue, push, open a PR, or
merge.
```

## `.claude/agents/task-architect.md:136-144` — after

```markdown
**Blocked-task recovery.** The runner starts you when a task is blocked, with
the task record, progress timeline, attempt-log tail, git state, current tip,
CI excerpt, and any conflict events. Diagnose the block. You may fix a
mechanical failure yourself, or spawn `task-triage` as a first-pass
diagnostician/fixer, `task-coder` for implementation, and `task-reviewer` for
review. `task-triage` is a leaf: it may commit a fix, but it does not spawn
agents. A missing `Fixture-Revision:` trailer on the tip commit is repaired by
amending the tip commit message (same tree and single parent); the runner
accepts that as a `fix` and re-records the fixture, review-fix, and
reviewer-start SHAs. Return the strict JSON verdict the brief specifies; the
runner applies the queue transition. In this mode do not mutate the queue,
push, open a PR, or merge.
```
