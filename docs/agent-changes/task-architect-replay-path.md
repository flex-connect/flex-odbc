# task-architect replay path — applyable proposal

- Target: `.claude/agents/task-architect.md:19-21`
- Status: open; apply from an interactive session outside the queue (queue
  briefs cannot write under `.claude/`).
- Contract: `docs/test-specs/phase-11/large-file-splits.md` (G7-8 narrowed
  scope) and `test-harness/tests/large_file_splits.rs`.
- Why: G7-8 converted `test-harness/src/function_baseline_replay.rs` into
  `test-harness/src/function_baseline_replay/mod.rs` plus responsibility
  submodules. The architect brief still cites the removed single file.

## Apply step

1. In `.claude/agents/task-architect.md:19-21`, replace the two
   `function_baseline_replay.rs` citations with the module path below. No other
   line in the file changes.

## Before (`.claude/agents/task-architect.md:19-21`)

```markdown
`test-harness/src/function_baseline_replay.rs` for `PENDING_REPLAY`. Never
read `docs/deferred/open.md`, `docs/deferred/archive/`, or
`function_baseline_replay.rs` whole. Resume at the record's `stage`; do not
```

## After (`.claude/agents/task-architect.md:19-21`)

```markdown
`test-harness/src/function_baseline_replay/mod.rs` for `PENDING_REPLAY`. Never
read `docs/deferred/open.md`, `docs/deferred/archive/`, or
`function_baseline_replay/mod.rs` whole. Resume at the record's `stage`; do not
```

## Verification recorded with this proposal (2026-12-28)

- `test-harness/src/function_baseline_replay/mod.rs` exists on the G7-8 branch;
  `test-harness/src/function_baseline_replay.rs` is removed.
- `PENDING_REPLAY` is re-exported from `function_baseline_replay/mod.rs` (it is
  defined in `policy.rs` and re-exported), so the search target still resolves.
- No other scanned agent-facing doc cites the removed path.
