# Agent instructions

The repository instructions live in [CLAUDE.md](./CLAUDE.md). Read it before
making changes; it covers the architecture, invariants, build and test
commands, specification precedence, and the role and worktree rules.

Quick pointers:

- Build, lint, and test from PowerShell 7 (`pwsh`) on Windows.
- Run `.\scripts\gate.ps1` before handoff.
- Work in your own worktree under `.worktrees/lane<N>`; never commit to local
  `main`.
- Per-function ODBC behavior is in the path-scoped `.claude/rules/odbc-*.md`
  files and the wire protocol rules in `.claude/rules/wire-protocol.md`.
