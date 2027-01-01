# architecture-evaluator setup path — applyable proposal

- Target: `.claude/agents/architecture-evaluator.md:58-62`
- Status: open; apply from an interactive session outside the queue (queue
  briefs cannot write under `.claude/`).
- Contract: `CLAUDE.md` ("Supported platform") and
  `docs/adr/0005-dsn-setup-dialog.md` decision 13.
- Why: DP3 split `sdk/src/setup_engine/dialog.rs` into
  `sdk/src/setup_engine/dialog/mod.rs` (model) and
  `sdk/src/setup_engine/dialog/win32.rs` (Win32 adapter). The evaluator's
  setup-surface exception still cites the removed single file. The other two
  setup paths in the same sentence, `setup/src/confirm.rs` and
  `setup/src/installer.rs`, are correct.

## Apply step

1. In `.claude/agents/architecture-evaluator.md:58-62`, replace the
   "Layering:" bullet with the After block below. The only content change is
   `sdk/src/setup_engine/dialog.rs` -> `sdk/src/setup_engine/dialog/win32.rs`;
   the longer path pushes `setup/src/installer.rs` onto the next line, which
   already carries the unchanged `ADR 0005 decision 13).` continuation, so the
   bullet stays inside the file's 80-column wrap. No other line in the file
   changes.

## Before (`.claude/agents/architecture-evaluator.md:58-62`)

```markdown
- Layering: ffi -> handles -> sidecar -> ipc; ADR 0003 ownership/placement;
  CLAUDE.md's OS-code rule: host-core OS-specific code stays in
  `sdk/src/platform.rs` and `sdk/src/ipc/`, with the setup-surface exception
  (`sdk/src/setup_engine/dialog.rs`, `setup/src/confirm.rs`,
  `setup/src/installer.rs`; ADR 0005 decision 13).
```

## After (`.claude/agents/architecture-evaluator.md:58-62`)

```markdown
- Layering: ffi -> handles -> sidecar -> ipc; ADR 0003 ownership/placement;
  CLAUDE.md's OS-code rule: host-core OS-specific code stays in
  `sdk/src/platform.rs` and `sdk/src/ipc/`, with the setup-surface exception
  (`sdk/src/setup_engine/dialog/win32.rs`, `setup/src/confirm.rs`,
  `setup/src/installer.rs`; ADR 0005 decision 13).
```

## Verification recorded with this proposal (2026-12-12; DP3 path update 2026-12-29)

- ADR 0005 decision 13 (lines 251-262) names `sdk/src/setup_engine/dialog.rs`,
  `setup/src/confirm.rs`, and `setup/src/installer.rs` as the setup-surface
  exceptions to the `sdk/src/platform.rs` / `sdk/src/ipc/` host-core rule.
- DP3 split the dialog module: `sdk/src/setup_engine/dialog/win32.rs` exists
  and `sdk/src/setup_engine/dialog.rs` is removed. `CLAUDE.md` now cites
  `sdk/src/setup_engine/dialog/win32.rs`.
- The surrounding sentence already matches decision 13; `sdk/src/platform.rs`
  and `sdk/src/ipc/` are unchanged, and every body line in the After block is
  at most 80 columns like the rest of the file.
- No other citation in the file is stale: the referenced `CLAUDE.md`,
  `DEVELOPMENT.md`, `docs/roadmap.md`, `docs/conformance-matrix.md`,
  `docs/adr/0001`-`0004`, `.claude/rules/*.md`, and
  `docs/architecture/*.md` targets exist.
