# Sidecar capabilities (Phase 0)

This spec covers task `0-sidecar-capabilities`: the additive `HelloResponse`
capability and its host decode. It is an infrastructure (proto/wire) change, not
an ODBC entrypoint. There is no SQL Server capture and no baseline scenario; the
fixture is the protocol bytes, the decode defaults, and the harness controls.

Task `0-drop-normalized-capability` (ADR 0017 §7 stage 2) removed the negotiated
`supports_normalized_sql` capability: field 12 of `HelloResponse` is now
`reserved` and must not be reused. `unimplemented_functions` (field 13) remains.
The protocol stays version 1.

## Normative sources

- `docs/adr/0017-host-sql-normalization.md` §2 (the rewrite rules), §4 (the
  `SQLNativeSql` return), and §7 stage 2 (unconditional normalization; the
  capability is removed).
- `docs/adr/0015-sample-implementations-and-conformance-tiers.md` §4 and §8
  (`--allow-unsupported`, the advertised `unimplemented_functions` list).
- Context only: https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlnativesql-function?view=sql-server-ver17
  (the first SQL-bearing entrypoint that consumed normalization). No ODBC
  entrypoint behavior or SQLSTATE changes here, so no Returns/SQLSTATE digest is
  copied.

## Wire fields

Additive to `HelloResponse` in `proto/driver.proto`; no `PROTOCOL_VERSION`
bump, no `HelloRequest` mirror.

| Field | Number | Type | Absent value | Notes |
|---|---|---|---|---|
| `unimplemented_functions` | 13 | `repeated string` | empty list | Function names the sidecar advertises as unimplemented (ADR 0015 §4/§8). |

Field 12 is `reserved` (it held the removed `supports_normalized_sql`) and must
not be reused. Back-compat: a version-1 sidecar that omits `unimplemented_functions`
decodes as an empty list; a default-valued `HelloResponse` encodes no field 13,
so the existing bytes are unchanged.

## Host decode semantics

`run_handshake` in `sdk/src/sidecar.rs` records the value on the session:

- `Sidecar::set_unimplemented_functions(Vec<String>)` / `Sidecar::unimplemented_functions() -> Vec<String>`
- `Environment::unimplemented_functions() -> Vec<String>`; a host-only or
  idle-closed environment reports an empty list (no channel).

There is no `supports_normalized_sql` accessor or session field: the host
normalizes every SQL-bearing entrypoint unconditionally.

## Harness controls (test-harness)

- `MOCK_SIDECAR_UNIMPLEMENTED_FUNCTIONS`: comma-separated list; each entry is
  trimmed and empty entries are dropped.
- `SidecarConfig::set_unimplemented_functions(&self, &[&str])`.
- `SidecarConfig::with_config` removes the variable so tests are isolated.
- `MOCK_SIDECAR_SUPPORTS_NORMALIZED_SQL` and
  `SidecarConfig::set_supports_normalized_sql` are removed.

## No behavior change

Normalization is unconditional, so the removed flag changes no host entrypoint
SQLSTATE or return code. The unimplemented-functions list is recorded only.

## Test cases

| Test | Assertion |
|---|---|
| `crates/flex-odbc-proto/tests/wire.rs::hello_response_capability_bytes_are_pinned` | `HelloResponse { version: 1, implementation: "x", unimplemented_functions: ["SQLColumns", "SQLGetData"] }` encodes to exactly `[0x08,0x01, 0x12,0x01,'x', 0x6A,0x0A,"SQLColumns", 0x6A,0x0A,"SQLGetData"]` (field 13 tag `0x6A` length-delimited). The field-12 bool tag `0x60` must not appear. |
| `crates/flex-odbc-proto/tests/wire.rs::hello_response_absent_capability_fields_decode_defaults` | `HelloResponse::decode(&[0x08, 0x01])` yields `version == 1` and an empty `unimplemented_functions`; a default-valued response encodes to `[0x08, 0x01, 0x12, 0x01, 'x']`, so field 13 is absent and no field-12 tag is emitted (the back-compat claim). |
| `test-harness/tests/sidecar_capabilities.rs::sidecar_capabilities` | A fresh ENV before any control reports an empty list; after `set_unimplemented_functions(&["SQLColumns", "SQLGetData"])` a fresh ENV reports `["SQLColumns", "SQLGetData"]`; after `set_unimplemented_functions(&[])` a fresh ENV reports an empty list. Each ENV is freed before the next alloc. Exactly one `#[test]` (process-global env). |

## Replay plan

- No `ScenarioDefinition` is added, no `REQUIRED_SCENARIOS` entry changes, and
  no `PENDING_REPLAY` entry is added or removed: there is no captured ODBC
  behavior to replay and no SQL Server capture for this task.
- Replay/portability classification: not applicable to unit fixtures. The
  harness test is a host-only SDK conformance test (`replay: none`,
  `portability: host`) and runs green in its own binary.

## Acceptance commands

```powershell
cargo test -q -p flex-odbc-proto --test wire -- --test-threads=1
cargo test -q -p flex-odbc-test-harness --test sidecar_capabilities -- --test-threads=1
```

Both are red before implementation: the proto test does not compile until field
12 is reserved and the remaining field exists, and the harness test does not
compile until the host decode and `SidecarConfig` control land.

## Conflicts / pending

- None. The reference is silent on these driver-internal capabilities; the ADRs
  are normative and define them. Field 12 is reserved by ADR 0017 §7 stage 2.
