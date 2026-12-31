# task-reviewer deferred-path wording — applyable proposal

- Target: `.claude/agents/task-reviewer.md:46-47`
- Status: open (operator-applied).
- Contract: new deferrals are recorded in `docs/deferred/open.md`;
  `docs/deferred.md` is the index and the recording instructions
  (`docs/deferred.md:1-8`, `CLAUDE.md:102,143`).
- Why: the reviewer brief still names `docs/deferred.md` as the deferral write
  target; new items go to `docs/deferred/open.md` plus the archive.

## `.claude/agents/task-reviewer.md:46-47` — before (verbatim)

```markdown
  until the architect fixes it or records an explicit deferral in
  `docs/deferred.md`. For a dependency addition, confirm
```

## `.claude/agents/task-reviewer.md:46-47` — after

```markdown
  until the architect fixes it or records an explicit deferral in
  `docs/deferred/open.md`. For a dependency addition, confirm
```

## Verification

- `.claude/agents/task-reviewer.md:44-49` is the security-finding bullet; only
  the deferral path changes, from `docs/deferred.md` to `docs/deferred/open.md`.
- `.github/PULL_REQUEST_TEMPLATE.md:10` carries the same path change in this
  PR.
- `docs/deferred/open.md` is the generated open-items view; `docs/deferred.md`
  is the index.
