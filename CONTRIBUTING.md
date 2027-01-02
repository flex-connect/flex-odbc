# Contributing to flex-odbc

## Getting started

1. **Fork** this repository and clone your fork.
2. Read [CLAUDE.md](./CLAUDE.md) for the architecture and invariants, and
   [BUILD.md](./BUILD.md) for prerequisites and build/test commands.

## Reporting issues

Use the GitHub issue forms to report a bug, ask a question, or request a
feature. Check the [tracking items](./docs/tracking/README.md) and
[development decisions](./docs/adr/0045-development-decisions.md) first — they
record what is implemented, planned, and deliberately deferred.

Issues are the intake and discussion surface. Durable decisions and scheduled
work live in the repository: a design decision belongs in `docs/adr/`, and
planned or deferred work in `docs/tracking/items/<YYYY-MM>/<id>.md`. When an
issue is promoted into one of those, it is closed with a pointer to the
document that now tracks it.

Do not open a public issue for a security vulnerability; follow
[SECURITY.md](./SECURITY.md).

## Making changes

1. Create a branch and work in a dedicated worktree under `.worktrees/<slug>`
   rather than on local `main` (`.worktrees/lane1` and `.worktrees/lane2`
   belong to the repository's task runner; pick your own slug). Add the main
   repository as `upstream` if you have not already:
   ```powershell
   git remote add upstream https://github.com/flex-connect/flex-odbc.git
   git fetch upstream
   git worktree add .worktrees/my-new-feature -b my-new-feature upstream/main
   ```
2. Make your changes and commit them with descriptive messages.
3. Push your branch to your fork.

## Submitting a pull request

1. Create a pull request from your branch to the main repository.
2. Ensure your changes are documented and tested.

## Before you submit

Run the repository gate from PowerShell 7 (`pwsh`) on Windows:

```powershell
.\scripts\gate.ps1
```

It runs `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets
-- -D warnings`, and `.\scripts\test.ps1 -Parallel` (pass `-Sequential` to
`gate.ps1` to confirm a parallel failure). See
[DEVELOPMENT.md](./DEVELOPMENT.md#test-strategy) for the test tiers and where a
test belongs.

- Add tests for new behaviour.
- For a new ODBC entrypoint, follow the test-first workflow in
  [CLAUDE.md](./CLAUDE.md#specification-precedence-and-test-first-workflow).

## License

By contributing to this project, you agree that your contributions will be
licensed under the Apache License 2.0.
