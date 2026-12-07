# SQLPostInstallerError return-value correctness (Phase 6)

Task: `6-setup-installer-bool`. Branch: `feat/setup-installer-bool`.

Scope: `setup/src/installer.rs` only — the dynamically resolved
`SQLPostInstallerError` signature, the retry predicate in
`post_installer_error`, the module/function comments, and hermetic unit tests
for the retry. This is a setup-DLL internal FFI/error-path fix, not a new ODBC
entrypoint.

No SQL Server oracle applies. There is no `ScenarioDefinition`,
`REQUIRED_SCENARIOS`, `function-baselines.json`, `query-baselines.json`,
`test-data/expected/*`, `PENDING_REPLAY`, replay classification, mock-sidecar,
proto, sample, or `tools/sqlserver-baseline` change for this slice. The unit
tests below are the fixture. The prior phase-6 frozen design
(`docs/test-specs/phase-6/setup-configdsn-headless.md`, Amendment 2026-12-06)
supplies the code-24 fallback and the 8-record queue rationale.

Normative sources, in order: the `SQLPostInstallerError` reference page
(digested below), the task/design-review G7 ABI statement, the prior phase-6
amendment, then the frozen decisions below where those leave a detail open.

## Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlpostinstallererror-function?view=sql-server-ver17
  (the brief's `sqlpostinstallerror` slug returns HTTP 404; the canonical page
  above resolves and is the one digested here)
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/configdsn-function?view=sql-server-ver17
  (names `ODBC_ERROR_DRIVER_SPECIFIC`; does not define its numeric value)

## Reference digest

Verbatim from the canonical page above. Do not paraphrase.

**Conformance** Version Introduced: ODBC 3.0

**Summary**

> **SQLPostInstallerError** provides a mechanism for a driver or translator
> setup library to report errors for the **ConfigDriver**, **ConfigDSN**, and
> **ConfigTranslator** functions to the installer error queue. Applications do
> not use this API; they use **SQLInstallerError** to retrieve the error.

### Syntax

```cpp
RETCODE SQLPostInstallerError(
     DWORD    fErrorCode,
     LPSTR    szErrorMsg);
```

### Arguments

> *fErrorCode* [Input] Installer error code.

> *szErrorMsg* [Input] Error message text.

### Returns

> SQL\_SUCCESS or SQL\_ERROR.

### Diagnostics

> **SQLPostInstallerError** does not post error values for itself. If the error
> was successfully posted to the installer error queue (retrievable using
> **SQLInstallerError**), SQL\_SUCCESS is returned. SQL\_ERROR will be returned
> if the value in the *dwErrorCode* argument is not one of the specified
> installer error codes.

### Related Functions

> | For information about | See |
> | --- | --- |
> | Adding, modifying, or removing a driver | [ConfigDriver](configdriver-function) |
> | Adding, modifying, or removing a data source | [ConfigDSN](configdsn-function) |
> | Setting a translation option | [ConfigTranslator](configtranslator-function) |

The page documents the retry rationale: posting a code the installer does not
recognize returns failure, so a second post with `ODBC_ERROR_GENERAL_ERR` (1)
is the documented way to keep the diagnostic retrievable. The page does not
enumerate the accepted codes, does not define `ODBC_ERROR_DRIVER_SPECIFIC`, and
says nothing about a missing `odbccp32.dll` or symbol.

## Frozen design

### Return width and sentinel

- The declared return is a 32-bit C `int`: `i32`. `RETCODE` and `BOOL` are both
  32-bit `int`s; the current `i16` is wrong under either reading, and calling
  the symbol through an `i16` signature is FFI-UB.
- The frozen reading is the SDK header's `BOOL SQLPostInstallerError(DWORD,
  LPSTR)` (design-review G7): `TRUE` is any non-zero value, `FALSE` is exactly
  `0`. A first post is a failure when it returns `0`; it is a success for any
  non-zero return. This is the predicate the coder changes.
- The page's `RETCODE` / `SQL_SUCCESS` / `SQL_ERROR` wording is recorded in
  Conflicts below. It is a documentation discrepancy with the header, not a
  second behavior: the frozen design does not read the return as `SQL_ERROR`
  (`-1`).

### Exactly one retry

- `post_installer_error(code, message)` posts `code` once.
- If that first post returns `FALSE` (`0`), it posts
  `ODBC_ERROR_GENERAL_ERR` (1) exactly once with the same message bytes, and
  then returns. It does not inspect the second result and does not loop: a
  retry that also returns `FALSE` produces two calls total, never three.
- If the first post returns `TRUE` (any non-zero), it posts nothing further.

### Installer unavailable

- A missing `odbccp32.dll` or a missing `SQLPostInstallerError` symbol means the
  installer is unavailable. In that state `post_installer_error` performs zero
  posts and zero retries.
- Why: the module's documented contract is "posting an error is a no-op" when
  the installer is unavailable. The reference's failure return is about a
  rejected error code, not an absent installer, and retrying a symbol that was
  never resolved cannot succeed. The synthesized `0` that `post_code` returns
  today must therefore not be conflated with a real `FALSE` from the DLL; the
  unavailable path must short-circuit before the first call.
- The non-Windows `post_installer_error` stays a no-op.

### Code 24 rationale stays

- The existing comment's substance is confirmed and stays: codes 1 through 23
  are installer-defined (`ODBC_ERROR_MAX` is 23), the invented
  `ODBC_ERROR_DRIVER_SPECIFIC` is 24 (`ODBC_ERROR_MAX + 1`) and is not
  SDK-defined, and the installer error queue holds 8 records. A rejected 24 (or
  a full queue) is exactly the case the `ODBC_ERROR_GENERAL_ERR` retry exists
  for. Only the condition wording changes from "result < 0" to "result is
  FALSE (0)"; the module/function comments must describe the `BOOL` return and
  the one-retry rule.

### Test seam

- Factor the post-and-retry decision into a helper that takes the post
  operation as a parameter, for example
  `fn post_with(post: Option<PostInstallerError>, code: u32, text: &[u8]) -> u32`
  (or an equivalent `FnMut(u32, &[u8]) -> i32` closure) that returns the number
  of calls made. `None` means unavailable and returns `0` calls without
  calling anything. `post_installer_error` passes
  `api().post_installer_error`.
- Tests inject a fake post that records every `code` it receives and returns a
  scripted `i32`. The seam is a test-only parameter or a factored helper; it
  must not expose a production knob, add a public API, or load a real
  `odbccp32.dll`. Tests run with `--test-threads=1`, so a test-local static
  recorder is acceptable; a closure that captures a `Vec<u32>` is simpler.
- A compile-time assertion in the test module assigns the fake to
  `PostInstallerError`, pinning `unsafe extern "system" fn(u32, *const u8) ->
  i32`.

## Required unit tests (`setup/src/installer.rs`)

Run `cargo test -q -p flex-odbc-setup -- --test-threads=1`.

Each test is hermetic: no real `odbccp32.dll`, no registry, no window.

1. `post_installer_error_retries_on_false` — fake returns `0` for code 24 and `1` for code 1; assert exactly two calls, codes `[24, 1]`, and the retry carries the same message bytes.
2. `post_installer_error_does_not_retry_on_true` — fake returns `1`; assert exactly one call with code 24 and no code-1 call.
3. `post_installer_error_retries_once_when_retry_also_fails` — fake returns `0` for both codes; assert exactly two calls, codes `[24, 1]`, never a third.
4. `post_installer_error_unavailable_posts_nothing` — pass `None` (or an absent operation); assert zero calls and zero retries; this is distinct from a fake that returns `0`.
5. `post_installer_error_posts_success_code_once` — fake returns `1` for an accepted code (for example 9); assert exactly one call with that code and no fallback.
6. `post_installer_error_signature_is_32_bit_bool` — the fake assigned to `PostInstallerError` compiles, pinning `i32` and the `extern "system"` calling convention.
7. `post_installer_error_retry_preserves_message` — assert the bytes passed to both calls are identical and NUL-terminated.
8. `get_config_mode_still_reads_bool` — unchanged behavior: a non-zero getter result yields `Some(mode)`, `0` yields `None`; guard against the signature change spilling into this path.

The production path is unchanged for callers: `ffi::finish` still calls
`post_installer_error(code, message)` and returns `0`/`1` for `ConfigDSN`.

## Expected outcomes

| Case | Fake first return | Fake retry return | Calls | Codes posted |
|---|---|---|---|---|
| Rejected code | `0` (FALSE) | `1` (TRUE) | 2 | `[24, 1]` |
| Accepted code | `1` (TRUE) | n/a | 1 | `[code]` |
| Retry also rejected | `0` (FALSE) | `0` (FALSE) | 2 | `[24, 1]` |
| Installer unavailable | n/a (`None`) | n/a | 0 | `[]` |

No SQLSTATE applies: this is not an ODBC handle call and the function posts no
diagnostic for itself (reference Diagnostics).

## Replay plan

- `DriverApi` methods needed: none.
- Replay test location and scenario filter: none. This slice adds no
  `ScenarioDefinition`; `test-harness/src/function_baseline_replay.rs` is
  untouched.
- `PENDING_REPLAY` entries this spec adds or removes: none.
- Assertions: the crate's unit tests above; no `step_matches`.
- Replay/portability classification: not applicable — there is no captured
  scenario to classify. No flex/portable scenario is added or changed.

## Out of scope

- No proto, wire message, sidecar, mock, or `sdk/` change.
- No new or changed DLL export; `flex_odbc_setup.dll` still exports only
  `ConfigDSN` and `ConfigDSNW`.
- No `samples/`, `scripts/`, `tools/sqlserver-baseline/`,
  `test-data/expected/*`, baseline, or `REQUIRED_SCENARIOS` change.
- No change to `ConfigDSN` return codes, `installer_code()`, the attribute
  grammar, scope resolution, or persistence.
- No real `odbccp32.dll` call in tests; no integration test that needs the
  installer installed.

## Conflicts / pending

- **Reference wording vs. header ABI (blocking confirmation).** The page's
  Syntax says `RETCODE SQLPostInstallerError(DWORD, LPSTR)` and Returns says
  "SQL\_SUCCESS or SQL\_ERROR". Under the ODBC RETCODE constants that is
  success `0`, failure `-1`, so the retry predicate would be `< 0`, and the
  current `if result < 0` would already be correct (apart from the `i16`
  width). The task and design-review G7 instead state the SDK header declares
  `BOOL`, with `TRUE` non-zero and `FALSE` `0`, making the current `< 0`
  unreachable and the retry predicate `== 0`. The prior phase-6 amendment also
  used the words "returns SQL_ERROR". The spec freezes the header/BOOL reading
  per the task; the architect must confirm the installed
  `Windows Kits\10\Include\<ver>\um\odbcinst.h` declaration before the coder
  changes the predicate. If the header says `RETCODE`, this fixture must be
  reissued with the `< 0` predicate and tests 1-3 flipped, not implemented as
  written.
- The page does not define the accepted-code range or
  `ODBC_ERROR_DRIVER_SPECIFIC`; the prior amendment's 1-23/24 and 8-record
  queue facts are retained as the documented rationale, not from this page.
- The missing-DLL no-op is a local contract, not a reference statement; the
  spec requires zero posts and zero retries on that path.
