# Domain types (Phase 11, tooling)

Plan task: `11-domain-types`. Findings: Grok 08 G8-9 (S3), G8-17 (P4),
G8-10 (S4), G8-18 (P5), and G8-20 (P7).

This is a **tooling** fixture, not an ODBC function capture. There is no ODBC
reference URL and no Reference digest is needed: this is a behavior-neutral
refactor with no ODBC reference. There is no SQL Server scenario, no
`ScenarioDefinition`, no `REQUIRED_SCENARIOS` change, no baseline JSON, no
`PENDING_REPLAY` work, and no `docs/archive/deferred.md` change. Nothing under
`tools/sqlserver-baseline/`, `test-data/expected/`, or `docs/archive/deferred.md`
changes. The tester changes only this spec and
`test-harness/tests/domain_types.rs`; the coder implements the enums, the
capabilities value object, the descriptor record/role types, and the
`SQLGetTypeInfo` table, plus the call-site updates they require.

## Scope

In scope (behavior-neutral refactor; no logic, SQLSTATE, wire-protocol, or
baseline change):

1. **C and SQL type enums (G8-9).**
   - Add `enum CType` with `#[repr(i16)]`, `TryFrom<i16>`, and exhaustive
     `size`, `is_character`, and `normalized` methods.
   - Add `enum SqlType`.
   - Replace the parallel-list free functions `is_known_c_type`,
     `is_known_parameter_c_type`, `normalize_output_c_type`,
     `is_character_c_type`, `c_type_size`, and `default_c_type`, and remove the
     `debug_assert!(c_type_size(...))` guard in the `convert` dispatch.
   - The enums may live in `sdk/src/odbc/convert/types.rs` or a submodule; the
     goal does not pin their file or the helper/accessor names beyond the
     listed methods.

2. **Capabilities value object and cursor capabilities (G8-17, G8-10).**
   - Replace the 11 `supports_*: AtomicBool` fields on `Sidecar`, the cancel
     capability in `Session`, and `unimplemented_functions: Mutex<Vec<String>>`
     with a `SidecarCapabilities` value object built once from `HelloResponse`.
   - Represent `unimplemented` as a `FunctionBitmap` built via `functions::id`.
   - Remove the `set_supports_*` / `supports_*` getter methods and the
     unimplemented/auth capability setters and getters on `Sidecar` (the
     verifier correction: 11 atomics + cancel; `handles/env.rs` wraps 5).
   - Remove the 5 capability re-wrappers in `sdk/src/odbc/handles/env.rs`:
     `supports_static_cursor`, `supports_wide_decimal`, `supports_bookmarks`,
     `supports_output_parameters`, and `supports_set_pos`.
   - Replace the four telescoping `StatementAttributes::set*` methods with one
     `set(attr, value, caps: CursorCapabilities, cursor)` taking a
     `CursorCapabilities { static_cursor, bookmarks, set_pos }` parameter
     object.

3. **Descriptor record binding and role (G8-18).**
   - Replace `DescriptorRecord`'s dual `binding: Option<ColumnBinding>` and
     `parameter: Option<ParameterBinding>` fields with
     `enum RecordBinding { None, Column(ColumnBinding), Parameter(ParameterBinding) }`.
   - Replace `Descriptor.kind: Option<DescriptorKind>` with
     `enum DescriptorRole { Implicit(DescriptorKind), Explicit }`.
   - Add `Descriptor::require_writable(field)` as the one role check.

4. **Named-field `SQLGetTypeInfo` table (G8-20).**
   - Replace the 14-positional-argument `basic(..)` helper and the 295-line
     `basic_types` call list in `sdk/src/odbc/type_info.rs` with a named-field
     `const BASIC: [TypeRow; 18]` table whose rows use
     `..TypeRow::CHARLIKE`.
   - The 18 rows preserve the existing catalog: type names, data types, column
     sizes, and literal prefixes, in `DATA_TYPE` order.

Out of scope:

- No logic, behavior, SQLSTATE, wire-protocol, or baseline change. The existing
  unit, ABI, SDK conformance, and golden suites are the behavior oracle and
  must stay green.
- No change to `scripts/`, `proto/`, `samples/`, `test-data/`,
  `tools/sqlserver-baseline/`, or `docs/archive/deferred.md`.
- No new dependencies (the test uses `std` only).
- No `StmtState` enum (design debt, G8-7).

## Target layout

### 1. `CType` and `SqlType`

- `enum CType` is defined in `sdk/src` with `#[repr(i16)]` and an
  `impl TryFrom<i16> for CType` (a `SQLSMALLINT` alias is accepted).
- `CType` has `size`, `is_character`, and `normalized` methods; each is
  exhaustive (no `_` wildcard arm).
- `enum SqlType` is defined in `sdk/src`.
- The free functions `is_known_c_type`, `is_known_parameter_c_type`,
  `normalize_output_c_type`, `is_character_c_type`, `c_type_size`, and
  `default_c_type` are gone from non-test code.
- `sdk/src/odbc/convert/to_c.rs` has no `debug_assert!(c_type_size(...))`
  guard.

### 2. `SidecarCapabilities`, `CursorCapabilities`, `StatementAttributes`

- `SidecarCapabilities` is defined in `sdk/src` (in `sidecar.rs` or a
  submodule) and is built from `HelloResponse` (a `From<HelloResponse>` /
  `From<&HelloResponse>` impl, or a function/method taking `HelloResponse` and
  returning `SidecarCapabilities`).
- `Sidecar` or `Session` holds a `SidecarCapabilities` value.
- `Sidecar` and `Session` have no `supports_*: AtomicBool` fields; `Sidecar`
  has no `unimplemented_functions: Mutex<Vec<String>>` field.
- `Sidecar` has no `set_supports_*` / `supports_*` methods, no
  `set_unimplemented_functions` / `unimplemented_functions` methods, and no
  `set_auth_capabilities` method. `Session` has no `set_supports_cancel` /
  `supports_cancel` methods.
- `FunctionBitmap` is defined in `sdk/src`; `SidecarCapabilities` holds a
  `FunctionBitmap`; `functions::id` is used in non-test code.
- `sdk/src/odbc/handles/env.rs` no longer defines the five capability
  re-wrappers `supports_static_cursor`, `supports_wide_decimal`,
  `supports_bookmarks`, `supports_output_parameters`, and `supports_set_pos`.
- `CursorCapabilities` is a struct with named fields `static_cursor`,
  `bookmarks`, and `set_pos` (all `bool`).
- `StatementAttributes` has one `set` method with four parameters, the third
  `CursorCapabilities` and the fourth `bool`; the three telescoping
  `set_with_capability`, `set_with_cursor_capabilities`, and
  `set_with_all_cursor_capabilities` methods are gone.

### 3. `RecordBinding` and `DescriptorRole`

- `enum RecordBinding` has variants `None`, `Column(ColumnBinding)`, and
  `Parameter(ParameterBinding)`.
- `DescriptorRecord` has no `Option<ColumnBinding>` or
  `Option<ParameterBinding>` field and has a `RecordBinding` field.
- `enum DescriptorRole` has variants `Implicit(DescriptorKind)` and `Explicit`.
- `Descriptor.kind` has type `DescriptorRole` (not `Option<DescriptorKind>`).
- `Descriptor::require_writable` exists, takes one field parameter, and is
  called from `Descriptor::set_field`.

### 4. `type_info.rs` `BASIC` table

- `sdk/src/odbc/type_info.rs` defines `const BASIC: [TypeRow; 18]`.
- `TypeRow` has an associated `const CHARLIKE: TypeRow`; every `BASIC` row is
  a named-field `TypeRow { ... }` literal using `..TypeRow::CHARLIKE`.
- The `fn basic` helper and the `basic(...)` call list are gone; `get_type_info`
  uses `BASIC`.
- The 18 rows preserve the existing catalog's type names, data types, column
  sizes, and literal prefixes in `DATA_TYPE` order.

Not pinned: the file holding `CType`, `SqlType`, `SidecarCapabilities`,
`FunctionBitmap`, or `CursorCapabilities`; the `SidecarCapabilities` field and
accessor names; the `FunctionBitmap` representation; the `Descriptor::kind()`
accessor signature; the `TypeRow` fields beyond the four catalog fields checked
here; and the `StatementAttributes::set` parameter names.

## Invariants

- Behavior unchanged: no logic, SQLSTATE, wire-protocol, or baseline change.
  The existing unit, ABI, SDK conformance, and golden suites are the behavior
  oracle and must stay green.
- The existing conversion, attribute, descriptor, and `SQLGetTypeInfo` tests
  pass unchanged.
- No new dependencies.
- `CType` is `#[repr(i16)]` with `TryFrom<i16>` and exhaustive methods; the
  parallel-list free functions are gone.
- `SidecarCapabilities` is built once from `HelloResponse`; no capability
  atomics remain on `Sidecar`/`Session`; `unimplemented` is a `FunctionBitmap`
  built via `functions::id`.
- `StatementAttributes` has one `set(attr, value, caps: CursorCapabilities,
  cursor)`; the telescoping methods are gone.
- `DescriptorRecord` uses `RecordBinding`; `Descriptor.kind` is
  `DescriptorRole`; `Descriptor::require_writable` is the role check.
- `type_info.rs` uses `const BASIC: [TypeRow; 18]` with named-field rows and
  preserves the catalog.

## Acceptance

From the repository root in PowerShell 7:

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --exclude flex-odbc-perf -- -D warnings
cargo test -q -p flex-odbc-test-harness --test domain_types -- --test-threads=1
cargo test -q -p flex-odbc --lib -- --test-threads=1
cargo test -q -p flex-odbc-test-harness -- --test-threads=1
cargo build -q -p flex-odbc-test-harness
cargo test -q -p flex-odbc-setup -- --test-threads=1
cargo build -q -p flex-odbc-perf
cargo test -q -p flex-odbc-perf -- --test-threads=1
.\scripts\gate.ps1
```

All must be green. `gate.ps1` skips `flex-odbc-perf`, so the perf build and
test lines are explicit. The existing unit, ABI, SDK conformance, and golden
suites in these commands are the behavior oracle.

## Test contract

`test-harness/tests/domain_types.rs` is the executable form of this spec. It
is a red structural assertion fixture: it fails on the current tree and passes
once the coder implements the four items. It adds no dependencies and reads
repository files relative to `CARGO_MANIFEST_DIR`'s parent.

The test normalizes CRLF to LF, strips Rust comments and string literals
(including raw strings) before scanning identifiers and paths, and strips
`#[cfg(test)]` items for "non-test code" assertions. It tokenizes cleaned
source for path, identifier, struct-field, enum-variant, function-signature,
and attribute checks, so formatting and whitespace do not matter. The
`type_info.rs` catalog check parses the `BASIC` array with string literals
preserved and resolves `..TypeRow::CHARLIKE` defaults.

| Test | Assertion |
| --- | --- |
| `ctype_and_sqltype_enums_replace_parallel_lists` | `enum CType` exists with `#[repr(i16)]`, `impl TryFrom<i16> for CType`, and exhaustive `size`/`is_character`/`normalized` methods (no `_` wildcard arm); `enum SqlType` exists; the free functions `is_known_c_type`, `is_known_parameter_c_type`, `normalize_output_c_type`, `is_character_c_type`, `c_type_size`, and `default_c_type` are gone from non-test code; `to_c.rs` has no `debug_assert!(c_type_size(...))` guard |
| `sidecar_capabilities_value_object_and_cursor_capabilities` | `SidecarCapabilities` is defined and built from `HelloResponse`; `Sidecar` or `Session` holds it; no `supports_*: AtomicBool` fields on `Sidecar`/`Session`; `Sidecar` has no `set_supports_*`/`supports_*`/`set_unimplemented_functions`/`unimplemented_functions`/`set_auth_capabilities` methods; `Session` has no `set_supports_cancel`/`supports_cancel` methods; `FunctionBitmap` is defined, held by `SidecarCapabilities`, and `functions::id` is used; `env.rs` no longer defines the five capability re-wrappers; `CursorCapabilities` has `static_cursor`, `bookmarks`, `set_pos`; `StatementAttributes::set` takes `(attr, value, CursorCapabilities, bool)` and the three `set_with_*` methods are gone |
| `descriptor_record_binding_and_role` | `enum RecordBinding` has `None`, `Column(ColumnBinding)`, `Parameter(ParameterBinding)`; `DescriptorRecord` has no `Option<ColumnBinding>`/`Option<ParameterBinding>` field and has a `RecordBinding` field; `enum DescriptorRole` has `Implicit(DescriptorKind)` and `Explicit`; `Descriptor.kind` is `DescriptorRole`; `Descriptor::require_writable` exists with one field parameter and is called from `set_field` |
| `type_info_basic_table_is_named_field_const` | `type_info.rs` defines `const BASIC: [TypeRow; 18]`; `TypeRow::CHARLIKE` exists; every row is a named-field `TypeRow { ... }` using `..TypeRow::CHARLIKE`; `fn basic` and `basic(...)` calls are gone; `get_type_info` uses `BASIC`; the 18 rows preserve the existing type names, data types, column sizes, and literal prefixes in `DATA_TYPE` order |

The test does not pin the file holding `CType`, `SqlType`, `SidecarCapabilities`,
`FunctionBitmap`, or `CursorCapabilities`, the `SidecarCapabilities` field or
accessor names, the `FunctionBitmap` representation, the `Descriptor::kind()`
accessor signature, or the `TypeRow` fields beyond the four catalog fields
checked here.

## Replay plan

- No `ScenarioDefinition`, no `REQUIRED_SCENARIOS` entry, and no
  `PENDING_REPLAY` entry is added or removed: there is no captured ODBC
  behavior in this task.
- Classification: not applicable to tooling. Every test is a host-only tooling
  fixture (`replay: none`, `portability: host`). All run green in their own
  binary after implementation. No SQL Server capture, no baseline JSON, no
  deviation entry in `docs/archive/deferred.md`.
- Behavior regression is frozen by the existing unit, ABI, SDK conformance, and
  golden suites in the acceptance commands, which must stay green.

Per-scenario outcome:

| Scenario | Classification | Fixture commit (red) | After implementation |
| --- | --- | --- | --- |
| `ctype_and_sqltype_enums_replace_parallel_lists` | host-only tooling | red: `CType`/`SqlType` are undefined and the six parallel-list free functions and `debug_assert!(c_type_size(...))` guard are present | **green** |
| `sidecar_capabilities_value_object_and_cursor_capabilities` | host-only tooling | red: `SidecarCapabilities`, `FunctionBitmap`, and `CursorCapabilities` are undefined; the 11 `supports_*` atomics, cancel atomic, `unimplemented_functions` mutex, setters/getters, env re-wrappers, and four telescoping `set*` methods are present | **green** |
| `descriptor_record_binding_and_role` | host-only tooling | red: `RecordBinding` and `DescriptorRole` are undefined; `DescriptorRecord` has dual `binding`/`parameter` Options; `Descriptor.kind` is `Option<DescriptorKind>`; `require_writable` is absent | **green** |
| `type_info_basic_table_is_named_field_const` | host-only tooling | red: `type_info.rs` has the 14-argument `basic(..)` helper and `basic_types` call list, no `const BASIC` or `TypeRow::CHARLIKE` | **green** |

## Conflicts / pending

- **Verifier corrections.** The agreed-findings list G8-17 as 12 atomics and
  `handles/env.rs` re-wrapping 7; the verifier corrected this to 11 atomics +
  cancel and 5 env re-wrappers. The test asserts the corrected counts: the five
  boolean capability getters in `env.rs` are gone, and `unimplemented_functions`
  is not pinned as an env re-wrapper.
- **`SidecarCapabilities` location and names not pinned.** The test accepts
  `SidecarCapabilities` in `sidecar.rs` or a submodule, and does not pin its
  field or accessor names, the `FunctionBitmap` representation, or whether the
  value lives on `Sidecar` or `Session`.
- **`CType`/`SqlType` location and helper names not pinned.** The test accepts
  the enums in `types.rs` or a submodule and does not pin variant names or
  helper/accessor names beyond the listed methods.
- **`Descriptor::kind()` accessor not pinned.** The test pins the `kind` field
  type (`DescriptorRole`) and the `require_writable` method, not the accessor
  signature.
- **`TypeRow` fields beyond the catalog check not pinned.** The test checks
  type names, data types, column sizes, and literal prefixes; the existing
  `type_info.rs` unit tests remain the full-catalog oracle.
- No ODBC reference or capture conflict applies; this is a tooling contract.
