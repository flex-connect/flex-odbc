# task-architect deferred-read brief — applyable proposal

- Target: `.claude/agents/task-architect.md:15-18`
- Status: applied 2026-12-25 by the token-usage workflow PR.
- Contract: `docs/deferred/open.md`, `docs/deferred.md`, and
  `docs/claude-code-token-tuning.md` Part B item 1.
- Why: the architect brief reads `docs/deferred.md` whole; search
  `docs/deferred/open.md` for the function name and `PENDING_REPLAY` instead.

## `.claude/agents/task-architect.md:15-18` — before (verbatim)

```markdown
Start by reading `CLAUDE.md`, the roadmap section for the task's phase
(search the heading; do not read `docs/roadmap.md` whole), the queue record,
and `docs/deferred.md`. Resume at the record's `stage`; do not redo a
completed stage.
```

## `.claude/agents/task-architect.md:15-18` — after

```markdown
Start by reading `CLAUDE.md`, the roadmap section for the task's phase
(search the heading; do not read `docs/roadmap.md` whole), and the queue
record. Search `docs/deferred/open.md` for the task's function name and for
`PENDING_REPLAY`; read only the matching `###` items (Grep, then Read with
offset and limit). Never read `docs/deferred/open.md` or
`docs/deferred/archive/` whole. Resume at the record's `stage`; do not redo a
completed stage.
```

## Note

The proposed `queue-proposer.md` brief
(`docs/agent-changes/queue-proposer-agent.md`) also names `docs/deferred.md`
and should be updated to `docs/deferred/open.md` when the rename is applied.
