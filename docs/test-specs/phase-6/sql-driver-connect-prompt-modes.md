# SQLDriverConnect DriverCompletion modes and prompting (Phase 6, ADR 0005 phase 3b)

Task: `6-setup-prompt-modes`. Branch: `feat/setup-prompt-modes`.

Scope: `driver_connect` and `driver_connect_w` honor all four
`DriverCompletion` values, the null-`WindowHandle` rule, the shared setup
engine's `Mode::ConnectPrompt` dialog, `SQL_NO_DATA` on cancel, and the
completed `OutConnectionString`. Phase 3a (DSN resolution and the merged
string) is landed; this phase changes neither the resolver nor the existing
captures.

Normative sources, in order: the Microsoft ODBC reference (digest below) and
ADR 0005 §5-§7 and §9 (`docs/adr/0005-dsn-setup-dialog.md`). Where this spec
freezes a host detail the ADR leaves open, this spec is the fixture.

## Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqldriverconnect-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlconnect-function?view=sql-server-ver17

`SQLConnect` shares the DSN resolution and has no `DriverCompletion`; its
phase-3a behavior is unchanged. The digest below is from the SQLDriverConnect
page.

## Reference digest

Verbatim from the SQLDriverConnect page above. Do not paraphrase.

### Arguments

*WindowHandle* [Input] Window handle. The application can pass the handle of the parent window, if applicable, or a null pointer if either the window handle is not applicable or **SQLDriverConnect** will not present any dialog boxes.

*OutConnectionString* [Output] Pointer to a buffer for the completed connection string. Upon successful connection to the target data source, this buffer contains the completed connection string. Applications should allocate at least 1,024 characters for this buffer.

If *OutConnectionString* is NULL, *StringLength2Ptr* will still return the total number of characters (excluding the null-termination character for character data) available to return in the buffer pointed to by *OutConnectionString*.

*BufferLength* [Input] Length of the \**OutConnectionString* buffer, in characters.

*StringLength2Ptr* [Output] Pointer to a buffer in which to return the total number of characters (excluding the null-termination character) available to return in \**OutConnectionString*. If the number of characters available to return is greater than or equal to *BufferLength*, the completed connection string in \**OutConnectionString* is truncated to *BufferLength* minus the length of a null-termination character.

*DriverCompletion* [Input] Flag that indicates whether the Driver Manager or driver must prompt for more connection information:

SQL\_DRIVER\_PROMPT, SQL\_DRIVER\_COMPLETE, SQL\_DRIVER\_COMPLETE\_REQUIRED, or SQL\_DRIVER\_NOPROMPT.

(For additional information, see "Comments.")

### Returns

SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_NO\_DATA, SQL\_ERROR, SQL\_INVALID\_HANDLE, or SQL\_STILL\_EXECUTING.

### SQLSTATE

When **SQLDriverConnect** returns either SQL\_ERROR or SQL\_SUCCESS\_WITH\_INFO, an associated SQLSTATE value may be obtained by calling **SQLGetDiagRec** with an *fHandleType* of SQL\_HANDLE\_DBC and an *hHandle* of *ConnectionHandle*. The following table lists the SQLSTATE values commonly returned by **SQLDriverConnect** and explains each one in the context of this function; the notation "(DM)" precedes the descriptions of SQLSTATEs returned by the Driver Manager. The return code associated with each SQLSTATE value is SQL\_ERROR, unless noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01004 | String data, right truncated | The buffer \**OutConnectionString* was not large enough to return the entire connection string, so the connection string was truncated. The length of the untruncated connection string is returned in \**StringLength2Ptr*. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 08001 | Client unable to establish connection | The driver was unable to establish a connection with the data source. |
| HY090 | Invalid string or buffer length | (DM) The value specified for argument *StringLength1* was less than 0 and was not equal to SQL\_NTS. (DM) The value specified for argument *BufferLength* was less than 0. |
| HY092 | Invalid attribute/option identifier | (DM) The *DriverCompletion* argument was SQL\_DRIVER\_PROMPT, and the *WindowHandle* argument was a null pointer. |
| HY110 | Invalid driver completion | (DM) The value specified for the argument *DriverCompletion* was not equal to SQL\_DRIVER\_PROMPT, SQL\_DRIVER\_COMPLETE, SQL\_DRIVER\_COMPLETE\_REQUIRED, or SQL\_DRIVER\_NOPROMPT. (DM) Connection pooling was enabled, and the value specified for the argument *DriverCompletion* was not equal to SQL\_DRIVER\_NOPROMPT. |
| IM007 | No data source or driver specified; dialog prohibited | No data source name or driver was specified in the connection string, and *DriverCompletion* was SQL\_DRIVER\_NOPROMPT. |
| IM008 | Dialog failed | The driver attempted to display its login dialog box and failed.*WindowHandle* was a null pointer, and *DriverCompletion* was not SQL\_DRIVER\_NO\_PROMPT. |

### Driver Guidelines (DriverCompletion paragraph)

Based on the value of *DriverCompletion*, the driver prompts the user for connection information, such as the user ID and password, and connects to the data source:

- SQL\_DRIVER\_PROMPT: The driver displays a dialog box, using the values from the connection string and system information (if any) as initial values. When the user exits the dialog box, the driver connects to the data source. It also constructs a connection string from the value of the **DSN** or **DRIVER** keyword in \**InConnectionString* and the information returned from the dialog box. It places this connection string in the \**OutConnectionString* buffer.
- SQL\_DRIVER\_COMPLETE or SQL\_DRIVER\_COMPLETE\_REQUIRED: If the connection string contains enough information, and that information is correct, the driver connects to the data source and copies \**InConnectionString* to \**OutConnectionString*. If any information is missing or incorrect, the driver takes the same actions as it does when *DriverCompletion* is SQL\_DRIVER\_PROMPT, except that if *DriverCompletion* is SQL\_DRIVER\_COMPLETE\_REQUIRED, the driver disables the controls for any information not required to connect to the data source.
- SQL\_DRIVER\_NOPROMPT: If the connection string contains enough information, the driver connects to the data source and copies \**InConnectionString* to \**OutConnectionString*. Otherwise, the driver returns SQL\_ERROR for **SQLDriverConnect**.

On successful connection to the data source, the driver also sets \**StringLength2Ptr* to the length of the output connection string that is available to return in \**OutConnectionString*.

If the user cancels a dialog box presented by the Driver Manager or the driver, **SQLDriverConnect** returns SQL\_NO\_DATA.

## Frozen matrix (architect decision)

These are the fixture. `driver_connect` and `driver_connect_w` are identical at
the boundary (the wide form is UTF-16LE with `SQLWCHAR`-unit counts).

### DriverCompletion values

`SQL_DRIVER_NOPROMPT` = 0, `SQL_DRIVER_COMPLETE` = 1, `SQL_DRIVER_PROMPT` =
2, `SQL_DRIVER_COMPLETE_REQUIRED` = 3 (Windows SDK). Any other value is
`SQL_ERROR`/`HY110`, checked driver-side before anything else so a direct-FFI
caller gets it without the Driver Manager. The reference marks HY110 "(DM)";
the driver-side check is a host choice mirroring the DM.

### Mode matrix

| Mode | Dialog | Condition |
|---|---|---|
| `SQL_DRIVER_NOPROMPT` | never | missing schema-required values after DSN + explicit merge -> `SQL_ERROR`/`08001` naming them in schema order; no sidecar connect request |
| `SQL_DRIVER_COMPLETE` | only when schema-required values are missing | otherwise connect without a dialog |
| `SQL_DRIVER_PROMPT` | always | prefilled even when complete |
| `SQL_DRIVER_COMPLETE_REQUIRED` | only when schema-required values are missing | same decision as COMPLETE; the prompt disables non-required controls |

- When the application string carries an explicit `DRIVER`, the DSN lookup is
  suppressed (`connect-dsn-resolution.md` §G): "DSN + explicit merge" in the
  table means the explicit application keywords only, with no DSN-entry values.
  The matrix itself is unchanged.
- "Required" means schema-required. With no setup schema configured there are
  no schema-required values, so COMPLETE and COMPLETE_REQUIRED never prompt
  (this preserves the shipped `driver.properties` behavior and the phase-3a
  captures). PROMPT always prompts, including with no schema, and then fails
  `IM008` if no schema can be loaded (see the prompt path).
- `NOPROMPT` with no schema keeps the existing behavior: an empty string is
  `08001`, and an absent DSN is the byte-exact raw echo.
- A null `WindowHandle` in any mode other than `NOPROMPT` is
  `SQL_ERROR`/`IM008`, unconditionally, even when the connection string is
  complete. The reference's HY092 is the Driver Manager's own check; the
  direct-FFI driver uses `IM008` per ADR 0005 §7. Both are recorded in
  "Conflicts / pending"; the HY092 capture deviation is in `docs/deferred.md`.

### Prompt path

- Prompting runs the shared setup engine in `Mode::ConnectPrompt`. Engine
  identity: the `DRIVER` keyword, else the resolved DSN's `Driver=` value, per
  ADR 0005 §9; default `flex-odbc`. With an explicit `DRIVER` the DSN term is
  absent (`connect-dsn-resolution.md` §G), so identity is the explicit keyword.
  The engine is loaded lazily, only when a prompt is needed.
- The configured provider runs when present; otherwise the built-in Win32
  dialog runs, parented to the decimal `HWND`. The dialog shows a supplied
  `DSN` name read-only (the user cannot rename the source mid-connect) and
  omits the name row when the connection string supplies no `DSN`. The prompt
  has no DSN description field.
- Cancel (provider `action: "cancel"` or dialog cancel) returns `SQL_NO_DATA`
  with no diagnostic; the output buffer and `StringLength2Ptr` are untouched
  and the connection is not open.
- No setup schema configured and a prompt is required -> `IM008` (dialog
  failed). Schema I/O or parse errors, and provider crash/malformed response/
  timeout/contract error, are also `IM008`. Host validation still failing after
  the engine's one retry, and registry read errors, are `SQL_ERROR`/`08001`.
- A sidecar rejection after a successful prompt maps through the existing
  operation reply and must not re-open the dialog or re-invoke the provider.
- Prefill: resolved DSN values + explicit application keywords (winning) +
  schema defaults. With an explicit `DRIVER` the DSN lookup is suppressed
  (`connect-dsn-resolution.md` §G), so the DSN term is empty and only explicit
  keywords + schema defaults prefill.

### OutConnectionString after a prompt

- Start from the phase-3a merged keyword set: explicit application keywords
  keep input order and win; DSN-entry keywords fill gaps. With an explicit
  `DRIVER` there is no DSN merge (`connect-dsn-resolution.md` §G): start from
  the raw input's explicit keywords, and no DSN-entry value appears. Overlay
  every prompted/defaulted value, then append prompted keys not already present
  in schema document order.
- Render `key=value;` with the existing brace-quoting; `DSN` first and `DRIVER`
  next; reserved keys (`DSN`, `DRIVER`, `UID`, `PWD`) upper-cased; values
  case-sensitive.
- Include `PWD` only when supplied or entered; never persist anything.
- Truncation is the existing `01004`/`SQL_SUCCESS_WITH_INFO` behavior; a null
  `OutConnectionString` returns the untruncated length and writes no text.
- The wide form mirrors ANSI in UTF-16LE with `SQLWCHAR`-unit counts and
  pair-safe truncation.

## Captured scenarios

The SQL Server baseline goes through `odbc32.dll` and the installed SQL Server
driver. A driver-owned prompt cannot be captured (it would open the SQL Server
driver's dialog), so only these headlessly safe DM/driver observations are
added. All existing phase-3a captures stay byte-identical.

- `driver_connect_invalid_driver_completion` - `DriverCompletion = 4` is rejected by the Driver Manager with `HY110` before the driver sees the call.
- `driver_connect_noprompt_missing_required` - a DRIVER-only string under `NOPROMPT` never prompts; the installed driver answers `SQL_ERROR`/`08001` ("Neither DSN nor SERVER keyword supplied").

Fixture changes: `ScenarioContext.Connect` gains `driverCompletion` and
`windowHandle` parameters and `DriverOnlyConnectString()`; the completion mode
and a non-null window are recorded in the step args only when they differ from
the historical NOPROMPT/null defaults, so existing captures do not move.

## Expected outcomes (capture)

| Call | Return | SQLSTATE | Match |
|---|---|---|---|
| `driver_connect_invalid_driver_completion` `SQLDriverConnect` | `SQL_ERROR` | `HY110` | `return`, `sql_state` |
| `driver_connect_noprompt_missing_required` `SQLDriverConnect` | `SQL_ERROR` | `08001` | `return`, `sql_state` |

Both assert diagnostic record 1 (`"first"`); message text stays unmatched.

## Host-conformance expectations

The captures cannot observe flex's driver-side matrix, the prompt, cancel, or
the completed string. These are frozen as host tests the coder adds in
`test-harness/tests/connection_driver_connect_prompt.rs`, using the mock
sidecar, the stub setup provider, and the `ScriptedDialog` seam from
`flex_odbc::setup::engine`. One line per test. The explicit-`DRIVER`
suppression tests are frozen in `connect-dsn-resolution.md` §H; the tests below
that seed a DSN without an explicit `DRIVER` are unchanged.

### Matrix and null HWND

- `driver_connect_noprompt_never_prompts` - NOPROMPT with a complete string connects and never invokes the provider or dialog.
- `driver_connect_noprompt_missing_required_08001_names_keys` - with a schema, missing required values after merge are `SQL_ERROR`/`08001`, the message names the keys in schema order, and no `connect` request is sent to the sidecar.
- `driver_connect_noprompt_unknown_dsn_forwards_unchanged` - an absent `DSN=` is forwarded byte for byte and does not synthesize `IM002` (phase-3a behavior; DM owns the capture).
- `driver_connect_complete_connects_when_no_required_missing` - COMPLETE with no schema-required values missing connects without a dialog, including with no schema configured.
- `driver_connect_complete_prompts_when_required_missing` - COMPLETE with a schema-required value missing runs the prompt.
- `driver_connect_complete_unknown_dsn_without_schema_connects` - an unknown DSN under COMPLETE with no schema has no required values and connects without a dialog.
- `driver_connect_complete_required_connects_when_no_required_missing` - COMPLETE_REQUIRED connects without a dialog when nothing required is missing.
- `driver_connect_complete_required_prompts_with_non_required_disabled` - COMPLETE_REQUIRED with a required value missing runs the prompt with a required-only flag in the dialog plan/model and the provider request; required fields stay enabled and prefilled, non-required controls are disabled.
- `driver_connect_prompt_always_prompts_even_when_complete` - PROMPT runs the dialog even with a complete string, prefilled from DSN + explicit keywords + schema defaults.
- `driver_connect_prompt_unknown_dsn_uses_driver_identity` - an unknown DSN under PROMPT still prompts, using the `DRIVER` keyword (or `flex-odbc` default) identity; the absent DSN supplies no values.
- `driver_connect_complete_null_window_im008` - COMPLETE with a null HWND is `SQL_ERROR`/`IM008`, even with a complete string.
- `driver_connect_complete_required_null_window_im008` - COMPLETE_REQUIRED with a null HWND is `SQL_ERROR`/`IM008`.
- `driver_connect_prompt_null_window_im008` - PROMPT with a null HWND is `SQL_ERROR`/`IM008` driver-side.
- `driver_connect_w_complete_null_window_im008` - the wide COMPLETE form applies the same unconditional IM008.
- `driver_connect_w_complete_required_null_window_im008` - the wide COMPLETE_REQUIRED form applies the same unconditional IM008.
- `driver_connect_w_prompt_null_window_im008` - the wide PROMPT form applies the same unconditional IM008.
- `driver_connect_invalid_completion_hy110` - a completion value outside 0..=3 is `SQL_ERROR`/`HY110` before any prompt, sidecar request, or output write.
- `driver_connect_w_invalid_completion_hy110` - the wide form applies the same driver-side HY110 check.

### Prompt path, cancel, and diagnostics

- `driver_connect_prompt_provider_configured_used` - a configured provider runs, receives the decimal HWND and the prefill, and its values complete the connection.
- `driver_connect_prompt_builtin_dialog_used_when_no_provider` - with no provider, the built-in dialog runs through the scripted seam.
- `driver_connect_prompt_provider_cancel_no_data` - provider `action: "cancel"` returns `SQL_NO_DATA`, posts no diagnostic, leaves the output buffer and `StringLength2Ptr` untouched, and leaves the connection unopened.
- `driver_connect_prompt_dialog_cancel_no_data` - dialog cancel has the same outcome.
- `driver_connect_w_prompt_cancel_no_data` - the wide form returns `SQL_NO_DATA` with the UTF-16LE output buffer and length pointer untouched.
- `driver_connect_prompt_without_schema_im008` - a required prompt with no configured schema is `SQL_ERROR`/`IM008`.
- `driver_connect_prompt_schema_io_error_im008` - an unreadable schema is `SQL_ERROR`/`IM008`.
- `driver_connect_prompt_schema_parse_error_im008` - an invalid schema is `SQL_ERROR`/`IM008`.
- `driver_connect_prompt_provider_crash_im008` - a nonzero exit is `SQL_ERROR`/`IM008`.
- `driver_connect_prompt_provider_malformed_im008` - malformed JSON is `SQL_ERROR`/`IM008`.
- `driver_connect_prompt_provider_timeout_im008` - a timeout is `SQL_ERROR`/`IM008`.
- `driver_connect_prompt_provider_contract_error_im008` - a wrong contract id is `SQL_ERROR`/`IM008`.
- `driver_connect_prompt_validation_retry_exhausted_08001` - host validation failing after the engine's one retry is `SQL_ERROR`/`08001`.
- `driver_connect_prompt_registry_read_error_08001` - a registry read error is `SQL_ERROR`/`08001`.
- `driver_connect_prompt_no_sidecar_spawn` - opening the prompt spawns no sidecar.
- `driver_connect_prompt_engine_loaded_lazily` - a NOPROMPT connect with no prompt never runs the dialog or the provider. (The schema is still read to enforce the schema-required `08001` rule above.)
- `driver_connect_sidecar_rejection_does_not_reprompt` - a sidecar rejection after a successful prompt maps through the operation reply and neither re-opens the dialog nor re-invokes the provider (invocation count stays 1).

### Completed OutConnectionString and wide form

- `driver_connect_prompt_completed_string_merge_order_and_quoting` - DSN first, DRIVER next, explicit keywords in input order, DSN fill-ins, prompted/defaulted values overlaid, prompted keys appended in schema document order, brace quoting and reserved-key upper-casing applied.
- `driver_connect_prompt_pwd_only_when_entered` - PWD appears only when supplied or entered and is never persisted.
- `driver_connect_prompt_does_not_persist` - a prompt writes no registry value.
- `driver_connect_prompt_truncation_01004` - a short buffer keeps `BufferLength - 1` characters plus a NUL, reports the untruncated count, and returns `SQL_SUCCESS_WITH_INFO`/`01004`.
- `driver_connect_prompt_null_output_length_only` - a null output buffer returns the untruncated length and writes no text.
- `driver_connect_prompt_w_mirrors_ansi` - the wide form produces the same string in UTF-16LE with `SQLWCHAR`-unit counts.
- `driver_connect_prompt_w_pair_safe_truncation` - wide truncation keeps whole units and does not split a surrogate pair.

## Replay plan

- `DriverApi` methods needed: none new. `driver_connect` and `connect` already
  exist in `test-harness/src/function_baseline_replay.rs`; the new completion
  and window arguments are not part of the replay ABI and the new scenarios
  never replay.
- Replay test location and scenario filter:
  `test-harness/tests/function_baseline_replay.rs` replays every
  `replay == "flex" && portability == "portable"` scenario. Run
  `cargo test -q -p flex-odbc-test-harness --test function_baseline_replay -- --test-threads=1`
  and the catalog/coverage unit tests with
  `cargo test -q -p flex-odbc-test-harness --lib function_baseline -- --test-threads=1`.
- `PENDING_REPLAY` entries this spec adds or removes: none. No new
  flex/portable scenario is introduced, so `replayable_scenarios_are_the_expected_set`
  does not change.
- Per-scenario outcome:
  - `driver_connect_invalid_driver_completion` - `flex`/`dm`: DM-produced
    HY110; reference-only, never replayed. The driver-side HY110 is a host
    test.
  - `driver_connect_noprompt_missing_required` - `capture-only`/`server`: the
    SQL Server driver's own `08001` is server-specific; never replayed. Flex's
    schema-required `08001` is a host test.
- Assertions: `step_matches` with the captured `return` and `sql_state`
  (diagnostic "first"). The full capture produced only insertions; the
  existing phase-3a captures did not move.

## Conflicts / pending

- **Reference vs capture, resolved as a deviation:** the reference's HY092 row
  says the Driver Manager returns HY092 for `SQL_DRIVER_PROMPT` with a null
  `WindowHandle`. The installed 64-bit Windows Driver Manager returns
  `SQL_ERROR`/`HY024` ("[Microsoft][ODBC Driver Manager] Invalid argument
  value"), reproducing with both a complete and a DRIVER-only string. HY092 is
  a Driver Manager check that never reaches the driver, and the reference
  governs, so the capture is not an expectation. The `driver_connect_prompt_null_window`
  scenario is dropped and the deviation is recorded in `docs/deferred.md`
  (observed DM HY024 vs reference HY092; needed: none — scenario dropped). The
  driver-side rule is unchanged: a null `WindowHandle` in any non-NOPROMPT mode
  is `SQL_ERROR`/`IM008` per ADR 0005 §7, a host test
  (`driver_connect_prompt_null_window_im008` and its COMPLETE/wide siblings).
- **DM vs driver:** the reference marks HY092 (PROMPT + null HWND) and HY110
  (invalid completion) "(DM)". The direct-FFI flex driver checks both itself
  (IM008 and HY110) because the ABI tests and the harness call the DLL
  directly. That IM008 rule is unconditional for every non-NOPROMPT mode, even
  a COMPLETE call whose string is complete (ADR 0005 §7), so flex is stricter
  than the DM/SQL Server path above. The driver-side expectations are host
  tests, not replay.
- **Coverage gap:** the baseline cannot capture a driver-owned prompt, cancel,
  or a completed `OutConnectionString`; those are host-conformance assertions.
  This is a coverage gap, not a reference/capture conflict.
- Phase 3a's `driver_connect_registered_dsn_truncated_output` stays in the
  golden replay set; this spec adds no `PENDING_REPLAY` entry.
- The explicit-`DRIVER`/DSN suppression and its reference tension are recorded
  and resolved in `connect-dsn-resolution.md` (§G and "Conflicts / pending").
  This spec's DriverCompletion matrix, captures, and replay set are unchanged.
