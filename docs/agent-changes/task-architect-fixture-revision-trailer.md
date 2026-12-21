# task-architect Fixture-Revision trailer rule — applyable proposal

- Target: `.claude/agents/task-architect.md` (`blocked` bullet, lines 83-89)
- Status: open (operator-applied).
- Contract: `scripts/queue-runner/briefs.ps1` (the architect brief's
  `Iteration:` paragraph), `scripts/check-fixture-freeze.ps1`, and
  `docs/queue-lanes.md` (Fixture freeze and reviewer tree check).
- Why: the runner brief now states the trailer rule, but the agent definition
  still lets the architect commit a documentation-only correction without
  mentioning the `Fixture-Revision:` trailer that `check-fixture-freeze.ps1`
  requires for any commit after the fixture commit that touches a frozen path.

## `.claude/agents/task-architect.md:83-89` — before (verbatim)

```markdown
- `blocked` — if you need a human decision, checkpoint `architect-blocked` with
  `-Detail 'needs human input: <one-line question>'` and stop. The runner turns
  that into an operator block; only `-Unblock` clears it. Do not use `-Block`
  on your own claimed task. A correction you can make — a wire field-number
  collision with `main`, a stale field or name in the frozen spec or ADR — is
  not a human decision: resume the tester for a spec revision, or commit a
  documentation-only correction yourself with the reason in the notes.
```

## `.claude/agents/task-architect.md:83-89` — after

```markdown
- `blocked` — if you need a human decision, checkpoint `architect-blocked` with
  `-Detail 'needs human input: <one-line question>'` and stop. The runner turns
  that into an operator block; only `-Unblock` clears it. Do not use `-Block`
  on your own claimed task. A correction you can make — a wire field-number
  collision with `main`, a stale field or name in the frozen spec or ADR — is
  not a human decision: resume the tester for a spec revision, or commit a
  documentation-only correction yourself with the reason in the notes. Any
  commit after the recorded fixture commit that touches a frozen path
  (`docs/test-specs/`, `test-data/expected/`,
  `tools/sqlserver-baseline/Scenarios/`) must carry a commit-message line
  matching `^Fixture-Revision:[ \t]*\S`; otherwise resume the tester and
  re-checkpoint `fixture-committed` (a documentation-only correction you commit
  yourself must include the trailer).
```
