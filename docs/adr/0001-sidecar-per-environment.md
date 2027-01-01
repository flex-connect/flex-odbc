# ADR 0001: One sidecar per environment, versioned envelope

- **Status:** Accepted. The versioned envelope and one session per environment
  are implemented. The process-lifetime decisions (spawn at environment
  allocation, child ownership, the sidecar Job Object, and kill/reap) are
  superseded by ADR 0007 decision 6, which makes gRPC the only transport.
- **Implementation:** implemented — `sdk/src/sidecar.rs`, `sdk/src/ipc/`
- **Date:** 2026-11-30
- **Deciders:** project owner
- **Related:** #3 (ODBCINST.INI configuration), #4 (Linux/unixODBC)
- **Amended by:** 0002 (IPC concurrency, timeouts, cancellation)

## Context

`flex_odbc.dll` exports the ODBC C API and delegates driver work to a sidecar
process. Today the host only forwards two operations — `SQLDriverConnect`
(`DriverConnectRequest`) and `SQLDisconnect` (an empty frame) — and spawns the
sidecar inside `connect()`, storing it on the connection handle.

That wire format is **unversioned and unreleased** (the crate is at 0.1.0), and
the sidecar implementer never sees `SQLAllocEnv`, `SQLSetEnvAttr`,
`SQLAllocConnect`, `SQLFreeHandle`, etc. The samples under `samples/` therefore
implement two callbacks, and the Java sample has no server at all. The intended
contract is that the **sidecar is the driver implementation**: it owns
environment initialization (including dependency loading), connection objects,
and later statements and execution. The host is a transport and marshal layer.

Two decisions were made for the redesign:

1. **One sidecar process per ODBC environment** (`SQLHENV`).
2. **A versioned message envelope** on the wire. Because no protocol has been
   released, the first versioned protocol is simply **version 1**.

## Decision

### 1. Process lifetime

- `SQLAllocHandle(SQL_HANDLE_ENV)` / `SQLAllocEnv` spawns the sidecar.
- `SQLAllocHandle(SQL_HANDLE_DBC)` / `SQLAllocConnect` allocates a
  **sidecar-side connection object**; it does not open the data source.
- `SQLConnect` / `SQLDriverConnect` open the data source on an allocated
  connection object.
- `SQLDisconnect` closes the data source but leaves the sidecar running.
- `SQLFreeHandle(SQL_HANDLE_DBC)` / `SQLFreeConnect` releases the connection
  object.
- `SQLFreeHandle(SQL_HANDLE_ENV)` / `SQLFreeEnv` closes the environment sidecar
  and reaps the child. Freeing an environment with live connections remains
  `SQL_ERROR` / `HY010`.

All connections under one environment share one process. This matches the ODBC
handle hierarchy but means requests on different connection handles must be
serialized inside the host (a per-environment transport mutex). This
serialization is a host choice, not a Driver Manager requirement: the Driver
Manager permits out-of-band `SQLCancel`, and different connection handles may run
concurrently subject to the driver's thread-safety level. ADR 0002 records the
Driver Manager rules and the cancellation design.

### 2. Wire protocol version 1: versioned envelope

The current payload-per-operation scheme is replaced by a `Request`/`Response`
envelope with an explicit protocol version, a request id, and a `oneof` body.
The existing 4-byte little-endian length framing and 64 MiB bound are unchanged.

```proto
syntax = "proto3";
package dev.flexconnect.odbc;

message Request {
  uint32 protocol_version = 1;  // 1
  uint64 request_id = 2;        // echoed in the response
  oneof body {
    HelloRequest hello = 10;
    AllocEnvRequest alloc_env = 11;
    FreeEnvRequest free_env = 12;
    SetEnvAttrRequest set_env_attr = 13;
    AllocConnectRequest alloc_connect = 14;
    ConnectRequest connect = 15;
    DisconnectRequest disconnect = 16;
    FreeConnectRequest free_connect = 17;
  }
}

message Response {
  uint32 protocol_version = 1;
  uint64 request_id = 2;
  oneof body {
    HelloResponse hello = 10;
    OperationResponse operation = 11;
  }
}

message HelloRequest {
  uint32 min_version = 1;
  uint32 max_version = 2;
}

message HelloResponse {
  uint32 version = 1;
  string implementation = 2;
}

message AllocEnvRequest {}
message FreeEnvRequest {}
message SetEnvAttrRequest {
  int32 attribute = 1;
  int64 value = 2;
}
message AllocConnectRequest {}
message ConnectRequest {
  string connection_string = 1;
  uint64 connection_id = 2;
}
message FreeConnectRequest {
  uint64 connection_id = 1;
}

message OperationResponse {
  bool success = 1;
  string sql_state = 2;
  string error_message = 3;
  uint64 connection_id = 4;  // set by alloc_connect
}
```

`DisconnectRequest` keeps its existing name but is now carried inside the
envelope, so the "empty frame means disconnect" rule disappears. A zero-length
frame is a protocol error.

### 3. Handshake and versioning

The first request after spawn is `hello` with the host's supported range
(`[1, 1]` today). The sidecar replies with the selected `version` and an
implementation name. If the version is unsupported, the host kills the child and
returns `SQL_ERROR` / `08001` (or logs and fails environment allocation). Any
message whose `protocol_version` is not the negotiated version is a protocol
error. Unsupported body variants are protocol errors.

`request_id` is monotonic per environment and echoed in the response. Data
dispatch is still ordered (one data request outstanding per environment), but the
id makes mismatches detectable and leaves room for correlation later. ADR 0002
keeps this as a host choice and adds an optional cancel control frame.

### 4. Handle mapping and diagnostics

- Host environment handle → one sidecar process.
- Host connection handle → `connection_id` allocated by the sidecar.
- `Execute`/`Fetch` (later) will add statement ids.

Every operation returns `OperationResponse`; the host maps `success`,
`sql_state`, and `error_message` onto the handle's diagnostic sink. Diagnostic
reads (`SQLGetDiagRec`/`SQLGetDiagField`) remain host-local: the sidecar supplies
the data, the host caches it. SQLSTATE defaults to `HY000` when the sidecar
returns an empty state; transport/protocol failures map to `08001`.

A failed `SQLAllocHandle(ENV)` has no handle for `SQLGetDiagRec` (the output
handle is null on error), so it returns `SQL_ERROR` and writes details to
stderr. A failed `SQLAllocHandle(DBC)` (`alloc_connect`) records its diagnostic
on the input environment handle, which the application can read with
`SQLGetDiagRec(SQL_HANDLE_ENV, ...)`. Operation failures after allocation carry
full diagnostics.

### 5. Configuration

The environment spawn uses the resolved `ODBCINST.INI` driver key, which is
the only configuration source (ADR 0007 decision 1a). The former
`FLEX_ODBC_CONFIG` override and `<dll>\config\driver.properties` /
`<dll>\driver.properties` files are removed. A missing or invalid configuration
is recorded on a host-only environment and reported by the connect
entrypoints, rather than failing `SQLAllocEnv`; `ProtocolType=protobuf`
remains required and the protocol version is negotiated in the envelope.

### 6. Samples and tests

The sidecar implementer surface becomes an explicit interface in each sample:

- `alloc_env` / `free_env`
- `set_env_attr`
- `alloc_connect` / `free_connect`
- `connect` / `disconnect`
- later: `execute` / `fetch`

The mock sidecar implements the versioned protocol (`ok`, `fail`, `close`,
`garbage`, `bad-version`, plus `die-after-env` and `die-after-connect` for
mid-session transport failures). `test-harness/tests` runs the lifecycle against
the mock, and the harness CLI runs the same scenario against the compiled Rust,
C#, and Java samples. Together they cover:

- environment allocation spawns one child; the mock's pid file is checked not
  to change when a second connection is allocated;
- two connections under the same environment share the child;
- disconnect keeps the child alive; free-connection + env free reaps it;
- sidecar-reported, handshake, and mid-session transport failures map to the
  right SQLSTATEs;
- version mismatch fails safely.

The SDK tests live under `tests/` and each sample's tests live beside its source
under `samples/`; `test-harness` provides the shared harness and the reusable
`flex-odbc-test-harness` CLI. The C# and Java samples implement the same
interface and have their own xunit/JUnit tests, and CI builds and tests all
three samples. Cross-implementation conformance runs through the harness at
both the linked-library and DLL levels (the C# sample is a CSV-only starter
and the Java sample defaults to H2, both running from their build artifacts).

## Implementation phases

Phases 1–3 are implemented. Phase 4 (the ODBC statement surface) is in
progress: `SQLExecDirect`, `SQLFetch`, and `SQLGetData` have landed, and
prepare/execute, metadata, binding, and cursor-close functions remain.

1. **Host + protocol + mock + Rust sample** — versioned envelope, host
   lifecycle, request serialization, diagnostics, unit/e2e/ABI test updates.
2. **C# sample** — implement the interface and add real xunit tests; add a CI
   job.
3. **Java sample** — add the missing server entrypoint and tests; add a CI job.
4. **Execute/fetch** — extend the envelope and implement the ODBC statement
   surface (separate ADR/issue).

## Consequences

- `SQLAllocEnv` now depends on configuration and a sidecar spawn; it can fail
  where it previously succeeded, and startup is slower.
- Environment allocation failures cannot carry diagnostics (no handle); details
  go to stderr.
- All connections under one environment are serialized through one transport.
  ADR 0002 keeps this as a host choice and adds out-of-band cancellation.
- The wire format changes before any release; there are no released sidecars to
  keep compatible, so the legacy unversioned format is simply replaced.
- Long-lived per-environment sidecars make orphan prevention more important.
  Implemented (#22): every spawned sidecar is assigned to a process-wide Windows
  Job Object with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`
  (`platform.rs::keep_child_on_host_exit`), so a crashed host reaps its children.
  Reuse and idle shutdown remain open under #22.
- `sdk/abi-tests` allocation tests now need a configuration and mock sidecar, or must
  use the export-table test only.

## Amendment (2026-12-01)

The contract is now a flat set of domain files under `proto/`: `driver.proto`
holds the envelope, and `env.proto`, `connection.proto`, `statement.proto`,
`result.proto`, `page.proto`, and `row.proto` hold domain messages. The package,
message names, field numbers, and oneof tags are unchanged, so the version 1
envelope snippet above remains historical and wire-accurate.
