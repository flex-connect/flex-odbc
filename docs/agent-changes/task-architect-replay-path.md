# task-architect replay path — applyable proposal

- Target: `.claude/agents/task-architect.md:19-21` and
  `.claude/skills/odbc-test-author/SKILL.md:112,131,159,162`
- Status: open; apply from an interactive session outside the queue (queue
  briefs cannot write under `.claude/`).
- Contract: `docs/test-specs/phase-11/large-file-splits.md` (G7-8 narrowed
  scope) and `test-harness/tests/large_file_splits.rs`.
- Why: G7-8 converted `test-harness/src/function_baseline_replay.rs` into
  `test-harness/src/function_baseline_replay/mod.rs` plus responsibility
  submodules. The architect brief and the `odbc-test-author` skill still cite
  the removed single file.

## Apply step

1. In `.claude/agents/task-architect.md:19-21`, replace the two
   `function_baseline_replay.rs` citations with the module path below. No other
   line in the file changes.
2. In `.claude/skills/odbc-test-author/SKILL.md:112,131,159`, replace the
   `test-harness/src/function_baseline_replay.rs` citations with
   `test-harness/src/function_baseline_replay/mod.rs`; at line 162 replace the
   bare `function_baseline_replay.rs` with `function_baseline_replay/mod.rs`.
   No other line in the file changes.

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

## Before (`.claude/skills/odbc-test-author/SKILL.md:111-113,130-131,158-162`)

```markdown
Every `ScenarioDefinition` carries `replay` and `portability` values that
decide how the harness treats it. `test-harness/src/function_baseline_replay.rs` replays
`replay == "flex" && portability == "portable"` scenarios only:
```

```markdown
  `pending_entries_name_real_flex_portable_scenarios` enforce the
  `PENDING_REPLAY` table in `test-harness/src/function_baseline_replay.rs`.
```

```markdown
2. Search `docs/deferred/open.md` for this function. Search
   `test-harness/src/function_baseline_replay.rs` for `PENDING_REPLAY`. Read
   only the matching sections (`Grep` or `Select-String -Context`, then `Read`
   with `offset` and `limit`). Never read `docs/deferred/archive/` or
   `function_baseline_replay.rs` whole.
```

## After (`.claude/skills/odbc-test-author/SKILL.md:111-113,130-131,158-162`)

```markdown
Every `ScenarioDefinition` carries `replay` and `portability` values that
decide how the harness treats it. `test-harness/src/function_baseline_replay/mod.rs` replays
`replay == "flex" && portability == "portable"` scenarios only:
```

```markdown
  `pending_entries_name_real_flex_portable_scenarios` enforce the
  `PENDING_REPLAY` table in `test-harness/src/function_baseline_replay/mod.rs`.
```

```markdown
2. Search `docs/deferred/open.md` for this function. Search
   `test-harness/src/function_baseline_replay/mod.rs` for `PENDING_REPLAY`. Read
   only the matching sections (`Grep` or `Select-String -Context`, then `Read`
   with `offset` and `limit`). Never read `docs/deferred/archive/` or
   `function_baseline_replay/mod.rs` whole.
```

## Verification recorded with this proposal (2026-12-28; skill file added 2026-12-29)

- `test-harness/src/function_baseline_replay/mod.rs` exists on the G7-8 branch;
  `test-harness/src/function_baseline_replay.rs` is removed.
- `PENDING_REPLAY` is re-exported from `function_baseline_replay/mod.rs` (it is
  defined in `policy.rs` and re-exported), so the search target still resolves.
- No other scanned agent-facing doc cites the removed path. The
  `.claude/skills/odbc-test-author/SKILL.md` citations above were exposed when
  task W23 added `.claude/skills/**/*.md` to the scan; the skill file is now
  covered by this proposal and by a temporary `$PendingOperatorChanges` entry
  in `scripts/check-agent-docs.ps1`.
