# Contributing to flex-odbc

We welcome contributions from the community! Please follow these guidelines when contributing:

## Getting Started
1. **Fork** this repository.
2. **Clone** your forked repository to your local machine.

## Reporting Issues

Use the GitHub issue forms to report a bug, ask a question, or request a
feature; each form collects the details that make the report actionable. Check
the [roadmap](./docs/roadmap.md) and [tracking items](./docs/tracking/README.md) first —
they record what is implemented, planned, and deliberately deferred.

Issues are the intake and discussion surface. Durable decisions and scheduled
work live in the repository: a design decision belongs in `docs/adr/`, planned
work in `docs/roadmap.md`, and a known issue that is being deferred in
`docs/tracking/items/<YYYY-MM>/<id>.md`. When an issue is promoted into one of those, it is closed
with a pointer to the document that now tracks it.

Do not open a public issue for a security vulnerability; follow
[SECURITY.md](./SECURITY.md).

## Making Changes
1. Create a new branch for your changes. Work in a dedicated worktree under
   `.worktrees/<slug>` rather than on local `main` (`.worktrees/lane1` and
   `.worktrees/lane2` belong to the repository's task runner; pick your own
   slug):
   ```powershell
   git worktree add .worktrees/my-new-feature -b my-new-feature origin/main
   ```
2. Make your changes and commit them with descriptive messages:
   ```powershell
   git commit -m "Add new feature"
   ```
3. Push your branch to the forked repository:
   ```powershell
   git push origin my-new-feature
   ```

## Submitting a Pull Request
1. Create a pull request from your branch to the main repository.
2. Ensure that your changes are well-documented and tested.

## Before You Submit
Run the repository gate from PowerShell 7 (`pwsh`) on Windows:

```powershell
.\scripts\gate.ps1
```

It runs `cargo fmt --all -- --check`,
`cargo clippy --workspace --all-targets -- -D warnings`, and
`.\scripts\test.ps1 -Parallel` (pass `-Sequential` to confirm a parallel
failure). The benchmark crate's tests run in CI's `Perf tests` job; run them
locally with `cargo test -p flex-odbc-perf -- --test-threads=1`.

- Add tests for new behaviour; [DEVELOPMENT.md](./DEVELOPMENT.md#test-strategy) explains which tier a test belongs to.
- For a new ODBC entrypoint, follow the test-first workflow in
  [CLAUDE.md](./CLAUDE.md#specification-precedence-and-test-first-workflow): the
  tester captures SQL Server scenarios and writes the spec before implementation.

## License
By contributing to this project, you agree that your contributions will be licensed under the Apache License 2.0.