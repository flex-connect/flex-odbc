# Contributing to flex-odbc

We welcome contributions from the community! Please follow these guidelines when contributing:

## Getting Started
1. **Fork** this repository.
2. **Clone** your forked repository to your local machine.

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
- Format and lint: `cargo fmt --all` and `cargo clippy --workspace --all-targets -- -D warnings`.
- Test: `cargo build -p flex-odbc-mock-sidecar`, then
  `cargo test --workspace -- --test-threads=1`.
- Add tests for new behaviour; [DEVELOPMENT.md](./DEVELOPMENT.md#test-strategy) explains which tier a test belongs to.
- For a new ODBC entrypoint, follow the test-first workflow in
  [CLAUDE.md](./CLAUDE.md#specification-precedence-and-test-first-workflow): the
  tester captures SQL Server scenarios and writes the spec before implementation.

## License
By contributing to this project, you agree that your contributions will be licensed under the Apache License 2.0.