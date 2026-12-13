# Contributing to flex-odbc

We welcome contributions from the community! Please follow these guidelines when contributing:

## Getting Started
1. **Fork** this repository.
2. **Clone** your forked repository to your local machine.

## Reporting Issues

Use the GitHub issue forms to report a bug, ask a question, or request a
feature; each form collects the details that make the report actionable. Check
the [roadmap](./docs/roadmap.md) and [deferred log](./docs/deferred.md) first —
they record what is implemented, planned, and deliberately deferred.

Issues are the intake and discussion surface. Durable decisions and scheduled
work live in the repository: a design decision belongs in `docs/adr/`, planned
work in `docs/roadmap.md`, and a known issue that is being deferred in
`docs/deferred.md`. When an issue is promoted into one of those, it is closed
with a pointer to the document that now tracks it.

Do not open a public issue for a security vulnerability; follow
[SECURITY.md](./SECURITY.md).

## Making Changes
1. Create a new branch for your changes:
   ```sh
   git checkout -b my-new-feature
   ```
2. Make your changes and commit them with descriptive messages:
   ```sh
   git commit -m "Add new feature"
   ```
3. Push your branch to the forked repository:
   ```sh
   git push origin my-new-feature
   ```

## Submitting a Pull Request
1. Create a pull request from your branch to the main repository.
2. Ensure that your changes are well-documented and tested.

## Before You Submit
- Format and lint: `cargo fmt --all` and `cargo clippy --workspace --all-targets --exclude flex-odbc-perf -- -D warnings`.
- Test: `cargo build -p flex-odbc-test-harness`, then
  `cargo test --workspace --exclude flex-odbc-perf -- --test-threads=1`.
- The benchmark crate is built and tested explicitly: `cargo test -p flex-odbc-perf`.
- Add tests for new behaviour; [DEVELOPMENT.md](./DEVELOPMENT.md#test-strategy) explains which tier a test belongs to.
- For a new ODBC entrypoint, follow the test-first workflow in
  [CLAUDE.md](./CLAUDE.md#specification-precedence-and-test-first-workflow): the
  tester captures SQL Server scenarios and writes the spec before implementation.

## License
By contributing to this project, you agree that your contributions will be licensed under the Apache License 2.0.