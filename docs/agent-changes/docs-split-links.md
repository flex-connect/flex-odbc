# Docs split: `.claude/` link updates — applyable proposal

- Targets: `.claude/agents/architecture-evaluator.md`,
  `.claude/agents/document-cartographer.md`,
  `.claude/rules/odbc-behavior.md`, `.claude/rules/wire-protocol.md`
- Status: open; apply after this PR merges. The lane cannot edit `.claude/`.
- Contract: `docs/README.md` (the docs index) and the pointer stubs at the old
  top-level paths.
- Why: the user-facing guides moved into `docs/user/` (end-user docs) and
  `docs/developer/` (sidecar implementer and contributor docs). The old paths
  remain as pointer stubs, but current-facing `.claude/` references should name
  the new paths.

Apply all four edits in one main-session change. No other `.claude/` file
references the moved guides.

## 1. `.claude/agents/architecture-evaluator.md:57` — before (verbatim)

```text
- CLAUDE.md, DEVELOPMENT.md, docs/adr/0001..0004, docs/roadmap.md,
  docs/conformance-matrix.md, and .claude/rules/*.md.
```

After:

```text
- CLAUDE.md, DEVELOPMENT.md, docs/adr/0001..0004, docs/roadmap.md,
  docs/developer/conformance-matrix.md, and .claude/rules/*.md.
```

## 2. `.claude/agents/document-cartographer.md:23-27` — before (verbatim)

```text
- `docs/conformance-matrix.md` and `docs/odbc-support.md` — export lists,
  wide counts, and supported/unsupported tables.
- `docs/grpc-deployment.md`, `docs/sidecar-guide.md`,
  `docs/odbcinst-config-plan.md`, `docs/ai-assisted-development.md`,
  `docs/queue-lanes.md`, `docs/queue-progress.md`.
```

After:

```text
- `docs/developer/conformance-matrix.md` and `docs/user/odbc-support.md` —
  export lists, wide counts, and supported/unsupported tables.
- `docs/user/grpc-deployment.md`, `docs/developer/sidecar-guide.md`,
  `docs/odbcinst-config-plan.md`, `docs/ai-assisted-development.md`,
  `docs/queue-lanes.md`, `docs/queue-progress.md`.
```

## 3. `.claude/rules/odbc-behavior.md:598` — before (verbatim)

```text
  install the same result set; see `docs/conformance-matrix.md` for the
  per-function column lists.
```

After:

```text
  install the same result set; see `docs/developer/conformance-matrix.md` for
  the per-function column lists.
```

## 4. `.claude/rules/wire-protocol.md:149` — before (verbatim)

```text
  ANSI subset in `docs/sidecar-guide.md` §5b, not the application's original
  text.
```

After:

```text
  ANSI subset in `docs/developer/sidecar-guide.md` §5b, not the application's
  original text.
```
