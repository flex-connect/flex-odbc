# SQLSTATE enum and diagnostic helpers (Phase 11, tooling)

Plan task: `11-sqlstate-diag`. Findings: Grok 08 G8-21 (A1), G8-23 (A3),
G8-33 (E5), and G8-16 (P3).

This is a **tooling** fixture, not an ODBC function capture. There is no ODBC
reference URL and no Reference digest is needed: this is a behavior-neutral
refactor with no ODBC reference. There is no SQL Server scenario, no
`ScenarioDefinition`, no `REQUIRED_SCENARIOS` change, no baseline JSON, no
`PENDING_REPLAY` work, and no `docs/archive/deferred.md` change. Nothing under
`tools/sqlserver-baseline/`, `test-data/expected/`, or `docs/archive/deferred.md`
changes. The tester changes only this spec and
`test-harness/tests/sqlstate_diag.rs`; the coder adds `enum SqlState` and
`StateCode`, changes `DiagSink::set`/`push` to take `impl Into<StateCode>`,
adds the `DiagSink` constructors and `truncated()`, renames `narrow` to
`saturate_to_smallint`, keeps only `handle_operation`, and adds `StatusReply`
and `map_reply`.

## Scope

In scope (behavior-neutral refactor; no logic, SQLSTATE, wire-protocol, or
baseline change):

1. **`SqlState` enum and `StateCode` conversion (G8-21).**
   - Add `enum SqlState` covering every distinct SQLSTATE code used in
     non-test host code under `sdk/src`, with `as_str()` returning the
     five-character code.
   - Add `StateCode` and make `DiagSink::set` and `DiagSink::push` take
     `impl Into<StateCode>`; replace the string-literal SQLSTATE arguments
     mechanically.
   - The current tree has **61 distinct SQLSTATE codes** in non-test host code
     (the review counted 58 and the verifier corrected to 62; the
     catalog-call-template refactor changed the tree). The 61 codes are:
     `01000`, `01002`, `01004`, `01S01`, `01S02`, `01S06`, `01S07`, `07005`,
     `07006`, `07009`, `07S01`, `08001`, `08002`, `08003`, `08S01`, `21S02`,
     `22001`, `22002`, `22003`, `22007`, `22008`, `22015`, `22018`, `24000`,
     `28000`, `34000`, `3C000`, `HY000`, `HY003`, `HY004`, `HY007`, `HY008`,
     `HY009`, `HY010`, `HY011`, `HY012`, `HY016`, `HY017`, `HY019`, `HY020`,
     `HY021`, `HY024`, `HY090`, `HY091`, `HY092`, `HY095`, `HY096`, `HY097`,
     `HY104`, `HY105`, `HY106`, `HY107`, `HY109`, `HY110`, `HY111`, `HYC00`,
     `HYT00`, `HYT01`, `IM001`, `IM002`, `IM008`.
   - The 11 codes that appear only in `#[cfg(test)]` code are `01FFA`, `01FFG`,
     `08004`, `12345`, `40000`, `42000`, `42S02`, `65535`, `65536`, `70000`,
     and `99999`; the enum may include them, but the test requires the 61 host
     codes. The four non-SQLSTATE five-character literals in `sdk/src` are
     `BEGIN`, `MONTH`, `NCHAR`, and `NCLOB`.
   - The current tree has 324 literal `.set`/`.push` calls (plus 6
     `.set_warning` calls) in non-test code, covering 48 distinct codes
     directly; the remaining 13 codes appear in other non-test contexts
     (constants, `handle_request_failure` arguments, `DiagRecord::new`, and
     mappings). The review's 267 call count and 58 distinct codes are from an
     earlier tree; the test pins the 61-code set, not the call count.

2. **`DiagSink` constructors, `truncated()`, and naming (G8-23, G8-33).**
   - Add `DiagSink` constructors `invalid_length`, `open_cursor`,
     `unexpected_reply`, and `transport`, and `DiagSink::truncated()`.
   - Replace the duplicated messages with the constructors/`truncated()`.
     Re-derived non-test counts in the current tree (exact literal / including
     format and variant prefixes): `"Invalid string or buffer length"` 33 / 40
     (review 57); `"Sidecar communication failed"` 13 / 21 (review 30);
     `"returned an unexpected response"` 18 (review 26);
     `"String data, right truncated"` 20 / 21 (review 19);
     `"Invalid cursor state: the statement has an open cursor"` 1 exact, with
     12 non-test `"24000"` diagnostics total (review 14); the exact
     `"HYT01", "08S01"` pair appears at 4 `handle_request_failure` call sites
     (review 13), with 12 `"HYT00"` timeout-state sites and 21 non-test
     `"08S01"` occurrences.
   - Rename `narrow` to `saturate_to_smallint` in
     `sdk/src/odbc/ffi/statement.rs`.
   - Keep only `handle_operation(&OperationResponse)`; remove
     `handle_operation_ref`.

3. **`StatusReply` trait and `map_reply` (G8-16).**
   - Add `trait StatusReply` with `status`, `success`, `sql_state`, `message`,
     `diagnostics`, and `REJECTED`, implemented for `OperationResponse` and
     `AttributeResponse`.
   - Add one `map_reply<R: StatusReply>(diags, r) -> SQLRETURN` replacing
     `handle_operation_ref`/`operation_error` and
     `handle_attribute_reply`/`attribute_error`/`attribute_status`.

Out of scope:

- **`WireState` validation is deferred to Part 6 (C4-8/D2).** Do not add
  `WireState` validation in this task. The deferred item is
  `DEF-2026-12-16-phase-10-part-6-diagnostic-completeness` in
  `docs/archive/deferred/open.md` (the brief's `docs/archive/deferred.md:60-70` reference is
  stale: `docs/archive/deferred.md` is 45 lines and the detail lives in
  `docs/archive/deferred/open.md` and `docs/audits/compliance/agreed-findings.md` C4-8).
- No logic, behavior, SQLSTATE, wire-protocol, or baseline change. The existing
  unit, ABI, SDK conformance, and golden suites are the behavior oracle and
  must stay green.
- No change to `scripts/`, `proto/`, `samples/`, `test-data/`,
  `tools/sqlserver-baseline/`, or `docs/archive/deferred.md`.
- No new dependencies (the test uses `std` only).

## Target layout

### 1. `SqlState`, `StateCode`, and `DiagSink::set`/`push`

- `enum SqlState` is defined under `sdk/src/` (location not pinned) and covers
  every code in the 61-code list above.
- `impl SqlState` has `fn as_str` returning the five-character code; the
  `as_str` body contains the string literal for every code in the list.
- `StateCode` is defined under `sdk/src/` (struct, enum, or type alias; not
  pinned) and `SqlState` converts into it.
- `DiagSink::set` and `DiagSink::push` take `impl Into<StateCode>` for the
  SQLSTATE argument. `set_warning` is not pinned by the test, but the enum
  covers every code it is called with.

### 2. `DiagSink` constructors, `truncated()`, `saturate_to_smallint`, and
`handle_operation`

- `impl DiagSink` has inherent methods `invalid_length`, `open_cursor`,
  `unexpected_reply`, `transport`, and `truncated`; each is called at least
  once in non-test code.
- The duplicated message literals are no longer repeated at call sites: in
  non-test code, the exact literal `"Invalid string or buffer length"` appears
  at most twice, `"Sidecar communication failed"` at most twice,
  `"String data, right truncated"` at most twice, and
  `"Invalid cursor state: the statement has an open cursor"` at most once;
  string literals containing `"returned an unexpected response"` number at
  most four, containing `"Sidecar communication failed"` at most ten,
  containing `"Invalid string or buffer length"` at most ten, and containing
  `"String data, right truncated"` at most five.
- `sdk/src/odbc/ffi/statement.rs` non-test code defines
  `fn saturate_to_smallint` and has no `fn narrow`; `saturate_to_smallint` is
  called at least once.
- `fn handle_operation` exists in non-test code, takes `&OperationResponse`,
  and `handle_operation_ref` is absent from non-test code.

### 3. `StatusReply` and `map_reply`

- `trait StatusReply` is defined under `sdk/src/` and declares `fn status`,
  `fn success`, `fn sql_state`, `fn message`, `fn diagnostics`, and
  `const REJECTED`.
- `impl StatusReply for OperationResponse` and
  `impl StatusReply for AttributeResponse` exist in non-test code.
- `fn map_reply<R: StatusReply>` exists in non-test code, takes a `DiagSink`
  and an `R`, returns `SQLRETURN`, and is called at least once.
- `handle_operation_ref`, `operation_error`, `handle_attribute_reply`,
  `attribute_error`, and `attribute_status` are absent from non-test code.

Not pinned: the file holding `SqlState`, `StateCode`, `StatusReply`, or
`map_reply`; the `SqlState` variant names; the `StateCode` representation; the
`DiagSink` constructor parameter lists; the `StatusReply` method signatures
beyond their names; the `map_reply` parameter names; and helper names beyond
the listed ones.

## Invariants

- Behavior unchanged: no logic, SQLSTATE, wire-protocol, or baseline change.
  The existing unit, ABI, SDK conformance, and golden suites are the behavior
  oracle and must stay green.
- `SqlState::as_str()` returns the same five-character codes as the current
  literals; the 61 host codes are all covered.
- `DiagSink::set` and `DiagSink::push` take `impl Into<StateCode>`.
- The four constructors and `truncated()` exist and are used; the duplicated
  messages are not repeated at call sites.
- `saturate_to_smallint` replaces `narrow`; `handle_operation` is the only
  operation mapper and `handle_operation_ref` is gone.
- `StatusReply` has the six items and both impls; `map_reply` replaces the old
  operation/attribute helpers.
- `WireState` validation is not added (deferred Part 6, C4-8/D2).
- No new dependencies.

## Acceptance

From the repository root in PowerShell 7:

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --exclude flex-odbc-perf -- -D warnings
cargo test -q -p flex-odbc-test-harness --test sqlstate_diag -- --test-threads=1
cargo test -q -p flex-odbc --lib -- --test-threads=1
cargo test -q -p flex-odbc-test-harness -- --test-threads=1
cargo build -q -p flex-odbc-test-harness
cargo run -q -p flex-odbc-test-harness -- --library --sidecar "$PWD\target\debug\flex-odbc-mock-sidecar.exe"
.\scripts\gate.ps1
```

All must be green. The unified golden run is the `cargo run` line (the same
command as `CLAUDE.md`). The existing unit, ABI, SDK conformance, and golden
suites in these commands are the behavior oracle.

## Test contract

`test-harness/tests/sqlstate_diag.rs` is the executable form of this spec. It
is a red structural assertion fixture: it fails on the current tree and passes
once the coder implements the refactor. It adds no dependencies and reads
repository files relative to `CARGO_MANIFEST_DIR`'s parent.

The test normalizes CRLF to LF, strips Rust comments, and strips `#[cfg(test)]`
items for "non-test code" assertions. It tokenizes non-test source with string
literals preserved for identifier, function-signature, trait-item, impl-block,
and exact-literal checks, so formatting and whitespace do not matter.

| Test | Assertion |
| --- | --- |
| `sqlstate_enum_covers_every_host_code` | `enum SqlState` exists under `sdk/src/`; `impl SqlState` has `fn as_str` whose body contains every one of the 61 pinned host codes; `StateCode` is defined; `DiagSink::set` and `DiagSink::push` take `impl Into<StateCode>` |
| `diag_sink_constructors_and_truncated_replace_messages` | `impl DiagSink` has `invalid_length`, `open_cursor`, `unexpected_reply`, `transport`, and `truncated`, each called at least once in non-test code; the duplicated message literals are not repeated at call sites; `ffi/statement.rs` defines `saturate_to_smallint` and has no `fn narrow`; `handle_operation` takes `&OperationResponse` and `handle_operation_ref` is absent |
| `status_reply_trait_and_map_reply_replace_old_helpers` | `trait StatusReply` declares `status`, `success`, `sql_state`, `message`, `diagnostics`, and `REJECTED`; `impl StatusReply for OperationResponse` and `impl StatusReply for AttributeResponse` exist; `fn map_reply<R: StatusReply>` takes a `DiagSink` and an `R`, returns `SQLRETURN`, and is called at least once; `handle_operation_ref`, `operation_error`, `handle_attribute_reply`, `attribute_error`, and `attribute_status` are absent from non-test code |
| `existing_sqlstate_behavior_unchanged_and_old_helpers_gone` | `SqlState::as_str` covers all 61 pinned five-character codes; `DiagSink::set`/`push` still exist; `handle_operation_ref`, `operation_error`, `handle_attribute_reply`, `attribute_error`, `attribute_status`, and `fn narrow` are absent from non-test code |

The test does not pin the file holding `SqlState`, `StateCode`, `StatusReply`,
or `map_reply`; the `SqlState` variant names; the `StateCode` representation;
the `DiagSink` constructor parameter lists; the `StatusReply` method
signatures beyond their names; the `map_reply` parameter names; or helper
names beyond the listed ones.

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
| `sqlstate_enum_covers_every_host_code` | host-only tooling | red: `enum SqlState` and `StateCode` are undefined; `DiagSink::set`/`push` take `&str` | **green** |
| `diag_sink_constructors_and_truncated_replace_messages` | host-only tooling | red: the constructors and `truncated()` are undefined; the duplicated messages appear at 40/21/18/21 non-test sites; `narrow` and `handle_operation_ref` exist | **green** |
| `status_reply_trait_and_map_reply_replace_old_helpers` | host-only tooling | red: `StatusReply` and `map_reply` are undefined; the old operation/attribute helpers exist | **green** |
| `existing_sqlstate_behavior_unchanged_and_old_helpers_gone` | host-only tooling | red: `SqlState::as_str` is undefined; the old helpers and `fn narrow` exist | **green** |

## Conflicts / pending

- **Distinct-code count.** The review counted 58 distinct codes and the
  verifier corrected to 62; the current tree (after the catalog-call-template
  refactor) has **61** distinct codes in non-test host code. The 11 test-only
  codes are listed in Scope; the test pins the 61 host codes and allows the
  enum to include test-only codes.
- **Message counts.** The review's counts (57/30/26/19/14/13) are from an
  earlier tree; the re-derived non-test counts are in Scope. The test asserts
  the duplication is gone, not the exact review numbers.
- **`docs/archive/deferred.md:60-70` is stale.** `docs/archive/deferred.md` is 45 lines; the
  deferred Part 6 item is
  `DEF-2026-12-16-phase-10-part-6-diagnostic-completeness` in
  `docs/archive/deferred/open.md` and `docs/audits/compliance/agreed-findings.md` C4-8.
  `WireState` validation stays out of scope.
- **No ODBC reference or capture conflict applies.** This is a tooling
  contract; the existing SQLSTATE tests are the behavior oracle.
