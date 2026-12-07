# SQLPostInstallerError return-value correctness (Phase 6)

Task: `6-setup-installer-bool`. Branch: `feat/setup-installer-bool`.

Scope: `setup/src/installer.rs` only — the dynamically resolved
`SQLPostInstallerError` signature, the retry predicate in
`post_installer_error`, the module/function comments, and hermetic unit tests
for the retry. This is a setup-DLL internal FFI/error-path fixture, not a new
ODBC entrypoint. Production behavior is unchanged except comment wording and
the test seam.

No SQL Server oracle applies. There is no `ScenarioDefinition`,
`REQUIRED_SCENARIOS`, `function-baselines.json`, `query-baselines.json`,
`test-data/expected/*`, `PENDING_REPLAY`, replay classification, mock-sidecar,
proto, sample, or `tools/sqlserver-baseline` change for this slice. The unit
tests below are the fixture. The prior phase-6 frozen design
(`docs/test-specs/phase-6/setup-configdsn-headless.md`, Amendment 2026-12-06)
supplies the code-24 fallback and the 8-record queue rationale.

Normative sources: the `SQLPostInstallerError` reference page (digested below),
the runtime probe recorded under Resolution, and the frozen decisions below.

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
recognize returns `SQL_ERROR`, so a second post with
`ODBC_ERROR_GENERAL_ERR` (1) is the documented way to keep the diagnostic
retrievable. The page does not enumerate the accepted codes, does not define
`ODBC_ERROR_DRIVER_SPECIFIC`, and says nothing about a missing `odbccp32.dll`
or symbol.

## Frozen design

### Return width and sentinel

- The declared return is a 16-bit `RETCODE` (`SQLRETURN`, `SQLSMALLINT`):
  `unsafe extern "system" fn(u32, *const u8) -> i16`. Keep `i16`; do not change
  it to `i32`. The page's `RETCODE` and the runtime probe both establish the
  16-bit signed result.
- `SQL_SUCCESS` is exactly `0`. `SQL_ERROR` is `-1`; `SQL_INVALID_HANDLE` is
  `-2`. Failure is any negative value; the predicate is `result < 0`. A return
  of `0` is success and does not retry.

### Exactly one retry

- `post_installer_error(code, message)` posts `code` once.
- If that first post returns a negative value, it posts
  `ODBC_ERROR_GENERAL_ERR` (1) exactly once with the same message bytes, and
  then returns. It does not inspect the second result and does not loop: a
  retry that also fails produces two calls total, never three.
- If the first post returns `0` (`SQL_SUCCESS`), it posts nothing further.

### Installer unavailable

- A missing `odbccp32.dll` or a missing `SQLPostInstallerError` symbol means the
  installer is unavailable. In that state `post_installer_error` performs zero
  posts and zero retries.
- Why: the module's documented contract is "posting an error is a no-op" when
  the installer is unavailable. The reference's failure return is about a
  rejected error code, not an absent installer, and retrying a symbol that was
  never resolved cannot succeed. The synthesized `0` that `post_code` returns
  today already avoids the retry because `0` is success; the seam must still
  keep `None` (unavailable) distinct from a real `0` by making zero calls.

### Code 24 rationale stays

- The existing comment's substance is confirmed and stays: codes 1 through 23
  are installer-defined (`ODBC_ERROR_MAX` is 23), the invented
  `ODBC_ERROR_DRIVER_SPECIFIC` is 24 (`ODBC_ERROR_MAX + 1`) and is not
  SDK-defined, and the installer error queue holds 8 records. A rejected 24 (or
  a full queue) is exactly the case the `ODBC_ERROR_GENERAL_ERR` retry exists
  for. Comments must describe the `RETCODE` return, the negative-is-failure
  predicate, and the one-retry rule.

### Test seam

- Factor the post-and-retry decision into a helper that takes the post
  operation as a parameter:
  `fn post_with(post: Option<PostInstallerError>, code: u32, text: &[u8]) -> u32`
  (or an equivalent `FnMut(u32, &[u8]) -> i16` closure) returning the number of
  calls made. `None` means unavailable and returns `0` calls without calling
  anything. `post_installer_error` passes `api().post_installer_error`.
- Tests inject a fake post that records every `code` it receives and returns a
  scripted `i16`. The seam is a test-only parameter or a factored helper; it
  must not expose a production knob, add a public API, or load a real
  `odbccp32.dll`. Tests run with `--test-threads=1`, so a test-local static
  recorder is acceptable; a closure that captures a `Vec<u32>` is simpler.
- A compile-time assertion in the test module assigns the fake to
  `PostInstallerError`, pinning `unsafe extern "system" fn(u32, *const u8) ->
  i16`.
- `get_config_mode` keeps its current `i32` signature and `!= 0` success test;
  this slice does not change it.

## Required unit tests (`setup/src/installer.rs`)

Run `cargo test -q -p flex-odbc-setup -- --test-threads=1`.

Each test is hermetic: no real `odbccp32.dll`, no registry, no window.

1. `post_installer_error_retries_on_sql_error` — fake returns `-1` for code 24 and `0` for code 1; assert exactly two calls, codes `[24, 1]`, and the retry carries the same message bytes. Any negative first return (including `SQL_INVALID_HANDLE` `-2`) takes the same branch.
2. `post_installer_error_does_not_retry_on_sql_success` — fake returns `0` for code 24; assert exactly one call with code 24 and no code-1 call.
3. `post_installer_error_retries_once_when_retry_also_fails` — fake returns `-1` for both codes; assert exactly two calls, codes `[24, 1]`, never a third.
4. `post_installer_error_unavailable_posts_nothing` — pass `None` (or an absent operation); assert zero calls and zero retries; this is distinct from a fake that returns `0`.
5. `post_installer_error_posts_accepted_code_once` — fake returns `0` for an accepted code (for example 9); assert exactly one call with that code and no fallback.
6. `post_installer_error_signature_is_16_bit_retcode` — the fake assigned to `PostInstallerError` compiles, pinning `i16` and the `extern "system"` calling convention.
7. `post_installer_error_retry_preserves_message` — assert the bytes passed to both calls are identical and NUL-terminated.
8. `get_config_mode_still_reads_nonzero_as_success` — unchanged behavior: a non-zero getter result yields `Some(mode)`, `0` yields `None`; guard against the seam change spilling into this path.

The production path is unchanged for callers: `ffi::finish` still calls
`post_installer_error(code, message)` and returns `0`/`1` for `ConfigDSN`.

## Expected outcomes

| Case | Fake first return | Fake retry return | Calls | Codes posted |
|---|---|---|---|---|
| Rejected code | `-1` (SQL_ERROR) | `0` (SQL_SUCCESS) | 2 | `[24, 1]` |
| Accepted code | `0` (SQL_SUCCESS) | n/a | 1 | `[code]` |
| Retry also rejected | `-1` (SQL_ERROR) | `-1` (SQL_ERROR) | 2 | `[24, 1]` |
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

## Resolution

The BOOL premise in design-review G7 is corrected; the reference page's
`RETCODE` wording is right.

- Direct probe of the installed 64-bit `odbccp32.dll` through the real setup
  DLL: `SQLPostInstallerError(5, msg)` returned `0` (`SQL_SUCCESS`);
  `SQLPostInstallerError(24, msg)` returned `65535` (`0xFFFF`), i.e. `-1` as a
  16-bit return (`SQL_ERROR`). A BOOL failure for code 24 would have been `0`,
  not `-1`.
- The ABI test `invalid_request_posts_an_installer_error` expected the newest
  queued code to be 5; the BOOL retry-on-0 changed it to 1 and failed
  (`left: 1, right: 5`), because the accepted post's `0` was misread as FALSE.
- Conclusion: the return is a 16-bit `RETCODE` (`SQL_SUCCESS` 0,
  `SQL_ERROR` -1); the original `i16` + `result < 0` predicate is correct. The
  reference page and the runtime capture agree, so there is no reference/capture
  conflict to defer. Production behavior is unchanged; this fixture adds the
  hermetic retry tests and corrects the comments against a future BOOL
  misreading.
