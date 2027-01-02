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

- For a new ODBC entrypoint, follow the test-first workflow in
  [CLAUDE.md](./CLAUDE.md#specification-precedence-and-test-first-workflow).

## Shell commands

The interactive shell is PowerShell 7 (`pwsh`) on 64-bit Windows. The Bash tool
and a user's `!` prefix run Git Bash, a different language: match the syntax to
where the command runs, and label every code fence `powershell` or `bash`.

- PowerShell: backtick for continuation, `$env:NAME` for environment variables,
  `.\script.ps1` for a local script, backslash paths. Git Bash: backslash at
  end of line for continuation, `$NAME` environment variables, `./script.sh`,
  forward-slash paths; a backtick starts command substitution, not a
  continuation.
- Never paste a multi-line PowerShell command into `!` or the Bash tool.
- Run `cargo`, `dotnet`, and `mvn` through PowerShell. Git Bash resolves `link`
  to coreutils' `/usr/bin/link`, so the MSVC linker fails with a misleading
  error.
- Use `pwsh` in any command shown to the user; do not hand out
  `powershell.exe` (Windows PowerShell 5.1) commands unless 5.1 is the target.

## Code style

- Rust edition 2024. Follow ODBC names; wrappers drop the `SQL` prefix
  (`SQLDriverConnect` → `driver_connect`). Do not invent `try_` or `_raw`.
  `cargo fmt` and `cargo clippy --workspace --all-targets -- -D warnings` must
  pass.
- Place host code by object and domain, not by function (ADR 0003); tests stay
  flat and domain-named (D16).
- Comments describe current behavior. No history comments ("legacy",
  "formerly", "used to"); history belongs in the ADR and git.
- Add tests for new behavior, and update `BUILD.md` / `DEVELOPMENT.md` when
  behavior or commands change.

## License

By contributing to this project, you agree that your contributions will be
licensed under the Apache License 2.0.
