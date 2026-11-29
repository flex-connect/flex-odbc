---
name: Communication Logic
description: Rules for Protobuf serialization and cross-process safety
alwaysApply: true
---

# Communication & AI Instructions

## 1. Protobuf Handshake Protocol
- **Length-Prefixing:** Because IPC pipes are streams, every Protobuf message sent over the wire must be prefixed by a 4-byte **little-endian** integer indicating the message size.
- **Bounded reads:** Never trust the length prefix. Reject frames over `MAX_FRAME_BYTES` (64 MiB) before allocating.
- **Batching:** Use the `RowSet` pattern in the `.proto` file. Never send a single row across the pipe; always batch up to the `max_rows` requested by the host to minimize context switching.
- **Ordered dispatch:** There is no message envelope or correlation ID. The host always knows the response type it expects (see the table in `sdk/src/ipc/mod.rs`); the sidecar must answer in order.

## 2. AI Coding Instructions
- **Memory Safety:** Prefer borrowing (`&[u8]`, `bytes::Bytes`) over copying payloads. Keep the framing layer allocation-free until the length has been validated.
- **FFI Boundaries:** Every exported ODBC function must be `extern "system"`, wrapped in the `guard` panic firewall, and must not unwind into the host process while holding a lock.
- **Error Mapping:** Always map Protobuf `sql_state` and `error_message` to ODBC diagnostics (`SQLGetDiagRec` / `SQLGetDiagField`).
- **Process Lifecycle:** The Rust host is responsible for the "Clean Kill" of the sidecar process during `SQLDisconnect` and on handle cleanup. Ensure no zombie processes are left behind.
- **Async Intent:** Use the streaming feature of the `Fetch` RPC to allow the host to overlap network I/O with data formatting.
