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

## Code Style
- Follow idiomatic Rust and the [Rust API Guidelines](https://rust-lang.github.io/api-guidelines/).
- Run `cargo fmt` and `cargo clippy --workspace --all-targets -- -D warnings` before submitting.

## Testing
- Run `cargo test --workspace` (build the mock sidecar first: `cargo build -p flex-odbc-mock-sidecar`).
- Add tests for any new features or bug fixes.

## License
By contributing to this project, you agree that your contributions will be licensed under the Apache License 2.0.