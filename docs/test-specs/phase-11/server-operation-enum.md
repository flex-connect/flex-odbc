# Server operation enum (Phase 11, tooling)

Plan task: `11-server-operation-enum`. Finding: Grok 08 G8-19 (P6).

This is a **tooling** fixture, not an ODBC function capture. There is no ODBC
reference URL and no Reference digest is needed: this is a behavior-neutral
refactor with no ODBC reference. There is no SQL Server scenario, no
`ScenarioDefinition`, no `REQUIRED_SCENARIOS` change, no baseline JSON, no
`PENDING_REPLAY` work, and no `docs/archive/deferred.md` change. Nothing under
`tools/sqlserver-baseline/`, `test-data/expected/`, or `docs/archive/deferred.md`
changes. The tester changes only this spec and
`test-harness/tests/server_operation_enum.rs`; the coder implements the
generated enum, the server API change, the C#/Java dispatcher changes, the
ADR 0007 §4a amendment, and the required unit tests.

## Scope

In scope (behavior-neutral refactor; no wire or ODBC behavior change):

1. **Generated `Operation` enum.** `crates/flex-odbc-proto/build.rs` generates
   `pub enum Operation` from the `Request.body` oneof in `proto/driver.proto`,
   one variant per oneof field (34 variants): `Hello`, `AllocEnv`, `FreeEnv`,
   `SetEnvAttr`, `AllocConnect`, `Connect`, `Disconnect`, `FreeConnect`,
   `Prepare`, `Execute`, `ExecDirect`, `Fetch`, `FreeStmt`, `GetInfo`,
   `GetTables`, `GetColumns`, `DescribeParam`, `GetPrimaryKeys`,
   `GetForeignKeys`, `GetStatistics`, `GetProcedures`, `GetProcedureColumns`,
   `GetTablePrivileges`, `GetColumnPrivileges`, `GetSpecialColumns`,
   `AuthConfig`, `RefreshAuth`, `Cancel`, `SetAttribute`, `GetAttribute`,
   `FreeCursor`, `MoreResults`, `SetPos`, `Enumerate`. The enum is exported
   from `flex-odbc-proto` (`flex_odbc_proto::Operation`), derives `Copy` (it is
   a field of `RequestContext`, which is `Copy`), and provides:
   - `pub fn of(body: &request::Body) -> Operation` — exhaustive, no wildcard
     arm; every `request::Body` variant maps to its `Operation` variant.
   - `pub const fn governed(self) -> bool` — true for the 23 governed
     operations, false for the 11 exempt ones.
   - `pub const fn as_str(self) -> &'static str` — the frozen snake_case
     `driver.proto` entry name (for example `"exec_direct"`, `"get_info"`).
     `Display` may also be implemented.
2. **Server API change.** `crates/flex-odbc-server/src/authorization.rs`:
   `RequestContext.operation` changes from `&'static str` to the generated
   `Operation` type. `request_context` has no wildcard `_ =>` arm (every body
   variant is handled explicitly; exempt variants yield `(None, None, None)`).
   `governed_operation` stays exhaustive with no wildcard and keeps its
   `Unknown` (no body) / `Exempt` / `Governed` classification and dispatch
   behavior. `format_audit_line` renders the frozen entry name so the audit
   line stays byte-identical (`operation=<name>`). `flex-odbc-server`
   re-exports `Operation` (for example `pub use flex_odbc_proto::Operation;`)
   so policy authors can name the type without depending on the proto crate
   directly.
3. **C# and Java dispatchers.**
   `samples/csharp-sample/src/Server/GrpcService.cs` `GovernedOperation` has no
   `_ => null` arm; every `Request.BodyOneofCase` member (including `None`) is
   listed explicitly, with the 23 governed names unchanged and exempt/`None`
   returning null.
   `samples/java-sample/src/main/java/dev/flexconnect/odbc/server/GrpcService.java`
   `governedOperation` has no `default: return null` arm; every
   `Request.BodyCase` member (including `BODY_NOT_SET`) is listed explicitly
   (prefer an exhaustive switch expression), with the 23 governed names
   unchanged and exempt/`BODY_NOT_SET` returning null. Behavior unchanged.
4. **ADR 0007 §4a amendment.** `docs/adr/0007-grpc-transport.md` §4a is amended
   for the server API change: the request context carries the generated
   `Operation` enum (not a string operation name), the classification is
   generated from the proto oneof, and the C#/Java dispatchers are exhaustive.
   ADR 0007 predates the grill rule and is grandfathered; record the amendment
   inline (like ADR 0003's `**Amendment (date).**` pattern) and do not create a
   new grill-notes file.
5. **Behavior unchanged.** Audit line format, denial shapes (`42000`, fixed
   message), governed/exempt classification, `InvalidArgument` for a request
   with no body when a policy is configured, and no-policy behavior all stay
   the same. Existing server tests that assert `context.operation == "set_pos"`
   or construct `RequestContext { operation: "connect", .. }` are updated by
   the coder to the enum type; the audit line text stays identical.

Out of scope:

- No wire-protocol change: no proto field, message, or capability bit changes.
- No ODBC behavior, SQLSTATE, baseline, or capture change.
- No new dependencies.
- No change to `scripts/`, `proto/`, or `test-data/`. The coder edits
  `samples/` for the dispatchers; the tester does not.
- No new grill-notes file for ADR 0007.

## Target contract

### Governed and exempt operations

Governed (23): `connect`, `prepare`, `execute`, `exec_direct`, `fetch`,
`get_info`, `get_tables`, `get_columns`, `get_primary_keys`, `get_foreign_keys`,
`get_statistics`, `get_procedures`, `get_procedure_columns`,
`get_table_privileges`, `get_column_privileges`, `get_special_columns`,
`describe_param`, `set_attribute`, `get_attribute`, `refresh_auth`, `set_pos`,
`more_results`, `enumerate`.

Exempt (11): `hello`, `alloc_env`, `free_env`, `set_env_attr`, `alloc_connect`,
`disconnect`, `free_connect`, `free_stmt`, `free_cursor`, `auth_config`,
`cancel`.

The 23 governed and 11 exempt names partition the 34 `Request.body` oneof
fields.

### Generated enum

- `crates/flex-odbc-proto/build.rs` reads `proto/driver.proto`, parses the
  `Request.body` oneof, and emits `pub enum Operation` with all 34 variants.
- The generated enum derives `Copy` and is exposed at the crate root through
  the generated module included by `crates/flex-odbc-proto/src/lib.rs`.
- `Operation::of` is exhaustive with no `_ =>` wildcard.
- `Operation::governed` is a `const fn` returning `bool`.
- `Operation::as_str` is a `const fn` returning `&'static str` with the frozen
  snake_case entry name.

### Server API

- `crates/flex-odbc-server/src/authorization.rs` imports/uses
  `flex_odbc_proto::Operation` and does not define its own `enum Operation`
  (the existing `Unknown`/`Exempt`/`Governed` classification enum is renamed or
  otherwise kept distinct from the generated type).
- `RequestContext.operation` has type `Operation`.
- `request_context` has no `_ =>` wildcard arm; every body variant is handled
  explicitly and exempt variants yield `(None, None, None)`.
- `governed_operation` has no `_ =>` wildcard arm and keeps its `Unknown` /
  `Exempt` / `Governed` classification and dispatch behavior.
- `format_audit_line` keeps the `operation={}` field and renders the frozen
  entry name (via `as_str` or `Display`), so the audit line stays byte-identical.
- `crates/flex-odbc-server/src/lib.rs` re-exports `Operation`.

### C# and Java dispatchers

- C# `GovernedOperation` has no `_ =>` arm, lists every
  `Request.BodyOneofCase` member derived from `proto/driver.proto` plus `None`,
  maps the 23 governed cases to their unchanged names, and returns null for
  exempt/`None`.
- Java `governedOperation` has no `default` arm, lists every
  `Request.BodyCase` member derived from `proto/driver.proto` plus
  `BODY_NOT_SET`, maps the 23 governed cases to their unchanged names, and
  returns null for exempt/`BODY_NOT_SET`.

### ADR 0007 §4a

- §4a mentions the generated `Operation` enum and the exhaustive classification
  generated from the proto oneof.
- §4a no longer describes the request context as carrying a string operation
  name.
- §4a records that the C# and Java dispatchers are exhaustive.
- The amendment is recorded inline in §4a (for example
  `**Amendment (2026-12-18).**`); no `0007-*-grill-notes.md` file is created.

## Required coder unit tests

The coder writes unit tests in `crates/flex-odbc-proto` and/or
`crates/flex-odbc-server` covering:

- `Operation::of` maps every `request::Body` variant to its `Operation`
  variant.
- `Operation::governed` is true for exactly the 23 governed operations and
  false for the 11 exempt operations.
- `Operation::as_str` returns every frozen entry name (for example
  `"exec_direct"`, `"get_info"`).
- The audit line stays byte-identical (the existing server tests updated to
  the enum type, plus a test that the rendered line matches the pre-change
  text).

The structural test in `test-harness/tests/server_operation_enum.rs` is the red
fixture; the coder's unit tests are the behavior oracle for the mapping and
audit-line text.

## Acceptance

From the repository root in PowerShell 7:

```powershell
cargo fmt --all -- --check
cargo test -q -p flex-odbc-proto -- --test-threads=1
cargo test -q -p flex-odbc-server -- --test-threads=1
cargo test -q -p flex-odbc-test-harness --test server_operation_enum -- --test-threads=1
.\scripts\gate.ps1
```

All must be green. The existing unit, ABI, SDK conformance, and golden suites
in `gate.ps1` are the behavior regression oracle and must stay green.

## Test contract

`test-harness/tests/server_operation_enum.rs` is the executable form of this
spec. It is a red structural assertion fixture: it fails on the current tree
and passes once the coder implements the change. It adds no dependencies and
reads repository files relative to `CARGO_MANIFEST_DIR`'s parent. It does not
reference `flex_odbc_proto::Operation` at compile time, so it compiles on the
current tree. It normalizes CRLF to LF, strips Rust comments/strings where
needed, strips C#/Java comments, and derives the 34 oneof field names from
`proto/driver.proto`.

| Test | Assertion |
| --- | --- |
| `operation_enum_is_generated_from_the_request_oneof` | `crates/flex-odbc-proto/build.rs` reads `proto/driver.proto`, parses the `Request.body` oneof, emits `pub enum Operation` deriving `Copy`, emits `pub fn of(...) -> Operation`, `pub const fn governed(self) -> bool`, and `pub const fn as_str(self) -> &'static str`, emits `request::Body` match arms, and emits no `_ =>` wildcard in its generated code; `crates/flex-odbc-proto/src/lib.rs` includes the generated module and does not hand-write `enum Operation`; `proto/driver.proto` has 34 `Request.body` oneof fields and the 23 governed plus 11 exempt names partition them |
| `server_request_context_uses_the_generated_operation` | `crates/flex-odbc-server/src/authorization.rs` imports/uses `flex_odbc_proto::Operation`, does not define its own `enum Operation`, has `RequestContext.operation` of type `Operation` (not `&'static str`), has no `_ =>` wildcard in `request_context` or `governed_operation`, and keeps `operation={}` in `format_audit_line` rendering the operation via `as_str` or `Display`; `crates/flex-odbc-server/src/lib.rs` re-exports `Operation` |
| `csharp_dispatcher_is_exhaustive` | `samples/csharp-sample/src/Server/GrpcService.cs` `GovernedOperation` has no `_ =>` arm, lists every `Request.BodyOneofCase` member derived from `proto/driver.proto` plus `None`, has string literals exactly equal to the 23 governed names, maps each governed case to its unchanged name, and returns null for exempt/`None` |
| `java_dispatcher_is_exhaustive` | `samples/java-sample/src/main/java/dev/flexconnect/odbc/server/GrpcService.java` `governedOperation` has no `default` arm, lists every `Request.BodyCase` member derived from `proto/driver.proto` plus `BODY_NOT_SET`, has string literals exactly equal to the 23 governed names, maps each governed case to its unchanged name, and returns null for exempt/`BODY_NOT_SET` |
| `adr_0007_section_4a_records_the_operation_enum` | `docs/adr/0007-grpc-transport.md` §4a mentions the generated `Operation` enum, records that the classification is generated from the proto oneof and exhaustive, no longer contains the old `operation name (the frozen` wording, records that the C# and Java dispatchers are exhaustive, and records the amendment inline; no `docs/adr/grill-notes/0007-grpc-transport-grill-notes.md` file exists |

The test does not pin the coder's chosen name for the renamed local
classification enum, the exact `Display` implementation, or the exact
formatting of the C#/Java switch arms beyond the required members, names, and
absence of a catch-all arm.

## Replay plan

- No `ScenarioDefinition`, no `REQUIRED_SCENARIOS` entry, and no
  `PENDING_REPLAY` entry is added or removed: there is no captured ODBC
  behavior in this task.
- Classification: not applicable to tooling. Every test is a host-only tooling
  fixture (`replay: none`, `portability: host`). All run green in their own
  binary after implementation. No SQL Server capture, no baseline JSON, no
  deviation entry in `docs/archive/deferred.md`.
- Behavior regression is frozen by the existing unit, ABI, SDK conformance,
  and golden suites in the acceptance commands, which must stay green.

Per-scenario outcome:

| Scenario | Classification | Fixture commit (red) | After implementation |
| --- | --- | --- | --- |
| `operation_enum_is_generated_from_the_request_oneof` | host-only tooling | red: `build.rs` does not read `driver.proto` or emit `Operation`/`of`/`governed`/`as_str` | **green** |
| `server_request_context_uses_the_generated_operation` | host-only tooling | red: `authorization.rs` defines its own `enum Operation`, `RequestContext.operation` is `&'static str`, `request_context` has `_ =>`, and `lib.rs` does not re-export `Operation` | **green** |
| `csharp_dispatcher_is_exhaustive` | host-only tooling | red: `GovernedOperation` has `_ => null` and omits the exempt/`None` cases | **green** |
| `java_dispatcher_is_exhaustive` | host-only tooling | red: `governedOperation` has `default: return null` and omits the exempt/`BODY_NOT_SET` cases | **green** |
| `adr_0007_section_4a_records_the_operation_enum` | host-only tooling | red: §4a still describes the request context as receiving the operation name and does not mention the generated `Operation` enum, the C#/Java dispatchers, or an inline amendment | **green** |

## Conflicts / pending

- **Local `Operation` name collision (resolved by the contract).** The existing
  `authorization.rs` classification enum is named `Operation`. The coder must
  rename it (or otherwise keep it distinct) so `RequestContext.operation` is
  the generated `flex_odbc_proto::Operation`; the structural test asserts
  `authorization.rs` does not define `enum Operation`.
- **Proto-derived dispatcher members.** The C# and Java tests derive the 34
  `Request.body` oneof field names from `proto/driver.proto` and convert them
  to the generated `BodyOneofCase` / `BodyCase` spellings. A future proto field
  addition fails the test until the dispatchers are updated.
- **ADR 0007 is grandfathered.** The amendment is inline in §4a; no new
  grill-notes file is created.
- No ODBC reference or capture conflict applies; this is a tooling contract.
