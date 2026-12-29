# Agent instructions

The repository instructions live in [CLAUDE.md](./CLAUDE.md). Read it before
making changes; it covers the architecture, invariants, build and test
commands, specification precedence, and the role and worktree rules.

Quick pointers:

- Build, lint, and test from PowerShell 7 (`pwsh`) on Windows.
- Run `.\scripts\gate.ps1` before handoff. The gate scopes tracking to the
  current task and reuses a green Rust result when only docs changed.
- Work in your own worktree under `.worktrees/lane<N>`; never commit to local
  `main`. Queue agents must not rebase, replay, or recreate the branch.
- Per-function ODBC behavior is in the path-scoped `.claude/rules/odbc-*.md`
  files. Wire protocol rules are in `.claude/rules/wire-protocol.md`,
  `.claude/rules/wire-capabilities.md`, and `.claude/rules/wire-results.md`.
  Configuration is in `.claude/rules/config.md`. `test-harness/**` loads
  `.claude/rules/test-harness.md`, which names the rule file to read.
