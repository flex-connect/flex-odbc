---
name: Architecture
description: Delivery format and project structure rules
alwaysApply: true
---

# Project Structure & Deliverables
The goal of **flex-odbc** is to provide a high-performance host that delegates data retrieval to external processes.

## 1. The Rust Shared Library (The Host)
- **Output:** A shared library (`.dll` on Windows, `.so` on Linux). Windows x64 is the only supported target today.
- **Entry Points:** Standard ODBC API exports (`SQLAllocHandle`, `SQLConnect`, `SQLDriverConnect`, `SQLDisconnect`, `SQLGetDiagRec`, ...). They live in `sdk/src/odbc/ffi.rs` and are wrapped in a panic firewall.
- **Responsibility:**
  - Read `driver.properties` to find the implementation path.
  - Spawn the external "Sidecar" process (Java, C#, etc.).
  - Serialize/Deserialize Protobuf messages over an IPC pipe.

## 2. The Discovery Mechanism
- Every driver instance must have a `.properties` file containing:
  - `implementation.cmd`: The shell command to start the sidecar.
  - `protocol.type`: Required; must be `protobuf`.
  - `ipc.mode`: `pipe` (implemented) or `socket` (not implemented).
- Resolution order: `FLEX_ODBC_CONFIG` (required when set), then `<DLL dir>\config\driver.properties`, then `<DLL dir>\driver.properties`. The process current directory is not searched.

## 3. The Implementation Samples
- Located in `/samples/rust_sample`, `/samples/java_sample`, and `/samples/csharp_sample`.
- These are standalone executables that speak the protocol on stdin/stdout and wait for commands from the host.
- The canonical schema is `proto/driver.proto`; C#/Java sources are regenerated with `scripts/compile_proto.ps1`.
