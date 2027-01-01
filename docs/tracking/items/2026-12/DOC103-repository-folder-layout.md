---
id: DOC103-repository-folder-layout
kind: issue
state: resolved
status_text: resolved (2026-12-30, task DOC103-repository-folder-layout, PR #1133)
title: Repository folder layout is undocumented for several top-level and docs folders, slowing agent navigation
date: 2026-12-28
track: docs
priority: low
effort: S
rationale: Agents and contributors have no single map of what each folder contains; DEVELOPMENT.md covers the code crates but omits docs/ subfolders, test-data/, installer/, fuzz/, .github/, and .claude/, and docs/README.md indexes only part of docs/.
evidence: `DEVELOPMENT.md:8-52`, `docs/README.md:11-52`, `.gitignore:106-109`, `docs/architecture/code-map.md`
action: Extend the `DEVELOPMENT.md` repository layout and the `docs/README.md` index to name every top-level folder and every `docs/` subfolder (including `architecture/`, `compliance/`, `concurrency/`, `design-patterns/`, `ffi/`, `memory/`, `performance/`, `security/`, `testing/`, `wire/`, `workflow/`, `agent-changes/`, `tracking/`), and add short folder-level pointers for `test-data/`, `installer/`, `fuzz/`, `.github/`, and `.claude/` (`rules/`, `agents/`, `skills/`, `hooks/`).
source: operator note (2026-12-28)
updated: 2026-12-31
---

- Function: docs
- Found by: operator, while asking whether folder layout is documented for agent navigation
- Observed: `DEVELOPMENT.md:8-52` documents `proto/`, `sdk/` (with `src/odbc/ffi/`,
  `handles/`, `oauth/`, `ipc/`, `setup_engine/`), `crates/`, `test-harness/`,
  `tools/`, `setup/`, `samples/`, `scripts/`, and `config/`, but omits `docs/`
  subfolders, `test-data/`, `installer/`, `fuzz/`, `.github/`, `.claude/`,
  `.config/`, and `.vscode/`. `docs/README.md:11-52` indexes only the
  sidecar-implementer and contributor guides, not the `docs/` subfolders
  `architecture/`, `compliance/`, `concurrency/`, `design-patterns/`, `ffi/`,
  `memory/`, `performance/`, `security/`, `testing/`, `wire/`, `workflow/`,
  `agent-changes/`, or `tracking/`. `docs/architecture/code-map.md` is a
  git-ignored generated snapshot (`.gitignore:106-109`), not a tracked folder
  map.
- Expected: one tracked, concise folder map that names each top-level folder
  and each `docs/` subfolder with a one-line purpose, linked from
  `DEVELOPMENT.md` and `docs/README.md`, so an agent can locate the right
  folder without scanning the tree.
- Needed: extend the `DEVELOPMENT.md` layout and the `docs/README.md` index as
  described in `action`; no code change.
- PR: #1133
- Resolved (2026-12-30, task DOC103-repository-folder-layout): extended the `DEVELOPMENT.md` repository
  layout to name every top-level folder (including `docs/`, `test-data/`,
  `installer/`, `fuzz/`, `.github/`, `.claude/` with `rules/`, `agents/`,
  `skills/`, `hooks/`, `commands/`, `.config/`, `.vscode/`, and untracked
  `.local/`, `.worktrees/`, and `target/`) and every `docs/` subfolder with a
  one-line purpose;
  added a "Documentation folders" section to `docs/README.md` naming every
  `docs/` subfolder and the remaining top-level docs files, linked to the
  `DEVELOPMENT.md` layout.
