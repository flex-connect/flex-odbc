# Read-material size cap (Phase 0, tooling)

Plan task: `refactor-m9-read-material-cap`. Findings: accepted memory finding
M9 (low) in `docs/audits/memory/agreed-findings.md` ("`read_material` reads a
token/PEM file whole with no size cap before the parser rejects an oversized
one") and accepted security finding S13 (low) in
`docs/audits/security/agreed-findings.md` ("`read_material` reads the whole token,
cert, or key file with no size cap").

This is a **tooling** fixture, not an ODBC function capture. There is no ODBC
reference URL and no Reference digest is needed: this is a behavior-preserving
refactor with no ODBC reference. There is no SQL Server scenario, no
`ScenarioDefinition`, no `REQUIRED_SCENARIOS` change, no baseline JSON, no
`PENDING_REPLAY` work, and no `docs/archive/deferred/open.md` change. Nothing under
`tools/sqlserver-baseline/`, `test-data/expected/`, `sdk/` (by the tester),
`proto/`, `samples/`, or `scripts/` changes from the tester. The tester changes
only this spec and `test-harness/tests/read_material_cap.rs`; the coder
implements the cap in `sdk/src/transport.rs`, adds unit tests there, and
updates the M9 status in `docs/audits/memory/agreed-findings.md` and the S13 status in
`docs/audits/security/agreed-findings.md` only.

## Scope

In scope (behavior-preserving refactor; no wire, server, or ODBC behavior
change):

1. **Cap material reads.** `read_material` (`sdk/src/transport.rs:622-629`)
   today calls `std::fs::read(path)` with no size check. Its callers are the
   token file (`read_token_file`, `:712`), the PEM certificate file
   (`read_pem_certs`, `:632`), and the PEM private-key file (`read_pem_key`,
   `:654`). Each caller enforces a documented byte cap before the file is read
   into memory.
2. **Caps.** Token file: **64 KiB (65,536 bytes)**. PEM certificate and PEM
   private-key files: **1 MiB (1,048,576 bytes)** each.
3. **Strict `>` boundary.** A file whose size is at or below the cap is
   accepted exactly as today (same parsing, validation, identity-pair check,
   and `Ok` plan). A file exactly at the cap is still accepted; only a file
   strictly larger than the cap is rejected.
4. **Metadata check before read.** The size check uses
   `std::fs::metadata(path)` and its `len()` before `std::fs::read(path)`. An
   oversized file is never read into memory.
5. **Error mapping.** An oversized file returns the existing
   `ConfigError::UnreadableMaterial { path, source }` (`sql_state()` is
   `IM001`) with the material's path in the message and no file contents in
   the message. `source` is a `std::io::Error` describing the excess; its exact
   `ErrorKind` is not pinned. A `metadata` failure keeps mapping to
   `ConfigError::UnreadableMaterial { path, source }` with the underlying
   `std::io::Error` (unchanged from the current `fs::read` failure mapping, for
   example a missing file).
6. **Implementation surface.** `sdk/src/transport.rs` (implementation and
   unit tests), plus the M9 and S13 status updates in
   `docs/audits/memory/agreed-findings.md` and `docs/audits/security/agreed-findings.md`. The
   internal signature of `read_material` and any cap constants or helpers are
   not pinned; one file for implementation. No public API change is required,
   no new dependency, no wire/proto change, no ODBC behavior change.

Out of scope:

- No change to token parsing, token validation, PEM parsing, or identity-pair
  validation for files at or below the cap.
- No change to accepted material types, loopback/remote credential rules, or
  the `IM001`/`IM002` classification.
- No wire-protocol, sidecar, mock, baseline, capture, or conformance change.
- No new dependency; no change to `Cargo.toml`/`Cargo.lock`.
- No change to `docs/archive/deferred/open.md` (no DEF entries).
- No `.claude/` writes.

## Target contract

- Token file cap is 65,536 bytes; PEM cert cap is 1,048,576 bytes; PEM key cap
  is 1,048,576 bytes.
- Size is checked with `std::fs::metadata(path)?.len()` strictly greater than
  the cap before `std::fs::read(path)`. Files at or below the cap follow the
  existing read/parse/validate path unchanged.
- An oversized token, cert, or key file returns
  `ConfigError::UnreadableMaterial { path, source }` with the configured
  material's path; `sql_state()` is `IM001`; the formatted error message
  contains the path and none of the file contents.
- A metadata failure (for example a missing file) maps to
  `ConfigError::UnreadableMaterial { path, source }` with the underlying
  `std::io::Error`.
- At-cap files are accepted: a 65,536-byte token file yields a valid plan; a
  1,048,576-byte valid cert PEM and 1,048,576-byte valid key PEM accepted
  today still yield a valid plan.
- Launch mode still reads no configured material.

## Required coder unit tests

The coder writes unit tests in `sdk/src/transport.rs` (in the existing
transport test module) covering:

- **Oversized rejects each material kind.** Over-cap token (65,537+ bytes),
  over-cap cert PEM (1,048,577+ bytes), and over-cap key PEM (1,048,577+
  bytes) each return `ConfigError::UnreadableMaterial` for that path with
  `IM001`, and the message contains no file contents.
- **At-cap accepts each material kind.** A 65,536-byte token file and
  1,048,576-byte valid cert/key PEM files are accepted (strict `>` boundary).
- **Metadata failure mapping.** A missing material path keeps returning
  `ConfigError::UnreadableMaterial` with the path and `IM001`.
- **No whole-file read over cap.** If the implementation is factored into a
  helper, a unit test with a `read_material`-level call (or a cap-parameter
  call) proves the over-cap check happens before reading; the exact helper
  name/signature is not pinned.

Existing transport and configuration tests (including
`read_material_returns_a_zeroizing_buffer`) must stay green unchanged.

The behavioral fixture in `test-harness/tests/read_material_cap.rs` is the red
fixture; the coder's unit tests are the in-crate behavior oracle.

## Acceptance

From the repository root in PowerShell 7:

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test -q -p flex-odbc --lib -- --test-threads=1
cargo test -q -p flex-odbc-test-harness --test read_material_cap -- --test-threads=1
.\scripts\gate.ps1
```

All must be green. The existing unit, ABI, SDK conformance, and golden suites
in `gate.ps1` are the behavior regression oracle and must stay green.

## Test contract

`test-harness/tests/read_material_cap.rs` is the executable form of this spec.
It drives `DriverConfig::grpc_client_plan` through the public SDK internals
(`DriverConfig`, `GrpcAuthKeys`, `TransportEndpoint`, `ConfigError`), builds
temporary material files with `tempfile`, mints a matching client cert/key pair
with the existing `flex_odbc_test_harness::grpc_conformance::Pki`, adds no
dependencies, and fails on the current tree because oversized token, cert, and
key files are accepted or misclassified instead of returning
`UnreadableMaterial`.

| Test | Assertion |
| --- | --- |
| `oversized_token_file_is_rejected` | A token file of 65,537 bytes (valid first-line token plus padding) returns `ConfigError::UnreadableMaterial { path, .. }` for the token path, `IM001`, message contains the path and not the token content (red: current tree accepts the token) |
| `oversized_cert_file_is_rejected` | A valid cert PEM padded to 1,048,577 bytes with a matching valid key returns `ConfigError::UnreadableMaterial { path, .. }` for the cert path, `IM001`, message contains the path and not the sentinel content (red: current tree has no cert cap) |
| `oversized_key_file_is_rejected` | A valid key PEM padded to 1,048,577 bytes with a matching valid cert returns `ConfigError::UnreadableMaterial { path, .. }` for the key path, `IM001`, message contains the path and not the sentinel content (red: current tree has no key cap) |
| `token_file_at_cap_is_accepted` | A 65,536-byte visible-ASCII token file yields `Ok` from `grpc_client_plan` (strict `>` boundary; green guard) |
| `pem_material_at_cap_is_accepted` | A valid cert PEM and valid key PEM each padded to exactly 1,048,576 bytes yield `Ok` from `grpc_client_plan` (strict `>` boundary; green guard) |
| `missing_material_maps_to_unreadable_material` | A missing token path and a missing cert path each return `ConfigError::UnreadableMaterial { path, .. }` for that path with `IM001` (green guard for metadata failure mapping) |

The fixture is deterministic and fast: it performs no network I/O, no
listener, and no sleep; every material file is bounded at 1 MiB + 1 byte in a
`tempfile::tempdir`. It does not pin the internal `read_material` signature,
cap constant names, or the `std::io::ErrorKind` of the oversized error.

## Replay plan

- No `ScenarioDefinition`, no `REQUIRED_SCENARIOS` entry, and no
  `PENDING_REPLAY` entry is added or removed: there is no captured ODBC
  behavior in this task.
- Classification: not applicable to tooling. Every test is a host-only tooling
  fixture (`replay: none`, `portability: host`). All run green in their own
  binary after implementation. No SQL Server capture, no baseline JSON, no
  deviation entry in `docs/archive/deferred/open.md`.
- Behavior regression is frozen by the existing transport/config tests and the
  full suite in the acceptance commands, which must stay green.

Per-scenario outcome:

| Scenario | Classification | Fixture commit (red) | After implementation |
| --- | --- | --- | --- |
| `oversized_token_file_is_rejected` | host-only tooling | red: oversized token accepted (no size cap) | **green** |
| `oversized_cert_file_is_rejected` | host-only tooling | red: oversized cert parsed instead of `UnreadableMaterial` (no size cap) | **green** |
| `oversized_key_file_is_rejected` | host-only tooling | red: oversized key parsed instead of `UnreadableMaterial` (no size cap) | **green** |
| `token_file_at_cap_is_accepted` | host-only tooling | green; guards strict `>` token boundary | **green** |
| `pem_material_at_cap_is_accepted` | host-only tooling | green; guards strict `>` PEM cert/key boundary | **green** |
| `missing_material_maps_to_unreadable_material` | host-only tooling | green; guards metadata failure mapping | **green** |

## Conflicts / pending

- No reference conflict and no capture dependency: one behavior-preserving cap
  covers both M9 and S13.
- M9 and S13 share the same implementation and fixture; the coder closes both
  status entries in the same PR.
- The single-file cap is the smallest fix named by both findings (metadata
  size check before `std::fs::read`, existing `UnreadableMaterial` error).
