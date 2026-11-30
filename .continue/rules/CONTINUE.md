# flex-odbc Project Guide

## Project Overview
**flex-odbc** is an open-source alternative to SimbaEngine and Progress DataDirect. It provides a high-performance host library that delegates data retrieval to external processes.

### Key Technologies
- **Programming Languages**: Rust (host), C#, Java (sidecar samples)
- **Frameworks and Libraries**: Protobuf, ODBC

### High-Level Architecture
- **Rust Shared Library (The Host)**: A shared library with standard ODBC API exports, written in Rust with a panic firewall at the C ABI boundary.
- **Discovery Mechanism**: Uses `.properties` files to configure the sidecar process and IPC mode.
- **Implementation Samples**: Java and C# sidecars that speak the protobuf protocol on stdin/stdout.

## Getting Started
### Prerequisites
- Rust stable (`rustup`), with the `x86_64-pc-windows-msvc` host toolchain.
- Visual Studio 2022 Build Tools (for `link.exe`).

### Installation Instructions
```powershell
git clone https://github.com/flex-connect/flex-odbc.git
cd flex-odbc
cargo build --release -p flex-odbc
# -> target\release\flex_odbc.dll
```

### Basic Usage Examples
- Configure `driver.properties` (or set `FLEX_ODBC_CONFIG`).
- Start the sidecar process using the specified command in `implementation.cmd`.
- Connect to the ODBC data source.

### Running Tests
```powershell
.\scripts\test.ps1
```
or
```powershell
cargo build -p flex-odbc-mock-sidecar
cargo test --workspace -- --test-threads=1
```

## Project Structure
### Main Directories
- **proto/**: The canonical `driver.proto` contract.
- **sdk/**: The Rust driver crate (`flex-odbc`, producing `flex_odbc.dll`).
- **crates/flex-odbc-proto/**: Shared prost-generated types.
- **tests/**: `mock-sidecar` (protocol test double) and `abi` (libloading export tests).
- **samples/**: Implementation samples in Java and C#.
- **scripts/**: Build, test, and proto-regeneration scripts.
- **config/**: Default `driver.properties`.

### Key Files
- `Cargo.toml` (workspace), `sdk/Cargo.toml`
- `README.md`: Project overview.
- `BUILD.md`: Build and test instructions.
- `DEVELOPMENT.md`: Repository layout, layers, and test strategy.
- `LICENSE`: Apache 2.0.

## Development Workflow
### Coding Standards
- Idiomatic Rust, `cargo fmt` and `cargo clippy -- -D warnings` must pass.
- Keep platform-specific code in `sdk/src/platform.rs` and `sdk/src/ipc/`.

### Testing Approach
- Ensure all tests pass before submitting a pull request.
- Add new tests for any new features or bug fixes.

### Build and Deployment Process
- Build with Cargo; `scripts/build_sdk.ps1` is a thin wrapper.
- The DLL must not import the ODBC Driver Manager (`odbc32`).

### Contribution Guidelines
- Fork the repository.
- Create a new branch for your changes.
- Make your changes and commit them with descriptive messages.
- Push your branch to the forked repository.
- Create a pull request.

## Key Concepts
### Domain-Specific Terminology
- **Sidecar Architecture**: Decoupling the ODBC entry point from the implementation via Protobuf.
- **Zero-Copy Intent**: Using Protobuf's efficiency to minimize latency compared to legacy SDKs.
- **Handle Registry**: Opaque integer tokens mapped to objects, so stale or bogus handles return `SQL_INVALID_HANDLE` instead of crashing.

### Core Abstractions
- Protobuf messages for communication between the host and sidecar processes.
- `Transport` trait for the IPC channel (pipe today, socket later).

### Design Patterns Used
- IPC (Inter-Process Communication) using pipes.
- Protobuf for efficient data serialization and deserialization.
- Panic firewall (`catch_unwind`) at every exported C function.

## Common Tasks
### Step-by-step guides for frequent development tasks
- Building the project: `cargo build --release -p flex-odbc`.
- Running tests: `scripts/test.ps1`.
- Configuring and starting sidecar processes via `config/driver.properties`.

### Examples of common operations
- Modifying `.properties` files for different configurations.
- Updating `proto/driver.proto` and regenerating code (Rust regenerates automatically; C#/Java via `scripts/compile_proto.ps1`).

## Troubleshooting
### Common issues
- Compilation errors: confirm the MSVC toolchain is installed.
- IPC communication failures: check that the sidecar keeps stdout clean (log to stderr only).

### Debugging tips
- Use `eprintln!` in the host or stderr in the sidecar; stdout carries framed protobuf.
- Inspect frame sizes and SQLSTATEs in diagnostics.

## References
### Links to relevant documentation
- [Protobuf Documentation](https://developers.google.com/protocol-buffers/docs/proto3)
- [ODBC API Reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/odbc-api-reference)
- [The Rust Programming Language](https://doc.rust-lang.org/book/)
