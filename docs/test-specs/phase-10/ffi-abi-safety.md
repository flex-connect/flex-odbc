# FFI/ABI safety: dialog panic containment, handle rollback, SQLSetPos width, export control, class registration (Phase 10, host/setup infrastructure)

Plan task: `10-ffi-abi-safety`. This slice is host and setup infrastructure, not
a new ODBC entrypoint. It has no SQL Server capture: it adds no baseline
scenario and changes no `test-data/expected/*`, `REQUIRED_SCENARIOS`, the golden
replay set, or `PENDING_REPLAY`. The baseline tool is not run.

Methods are named after the ODBC entrypoint without the `SQL` prefix
(`alloc_handle`, `set_pos`); Win32 and Rust helpers are named for what they do
(`window_proc`, `register_dialog_class`, `dialog_module_handle`,
`decode_driver_ansi`, `decode_driver_wide`).

Findings covered: G5-3, G5-4, G5-13, G5-14, G5-19, G5-20, G5-22, G5-24, G5-25,
G5-26, G5-28, and the dialog path of G5-2 (`docs/audits/ffi/agreed-findings.md`).

## Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetpos-function?view=sql-server-ver17
- ADR 0020 `docs/adr/0020-config-driver.md` (decision 1 and Context)
- ADR 0005 `docs/adr/0005-dsn-setup-dialog.md` (decision 13)
- `docs/audits/ffi/agreed-findings.md` (findings and ledger line 76)
- Win32 API documentation for `GWLP_USERDATA`, `RegisterClassW`,
  `UnregisterClassW`, `GetModuleHandleExW`, `GetMessageW`, `PostQuitMessage`,
  and `CreateWindowExW`.

## Reference digest

Verbatim from the SQLSetPos page above. Do not paraphrase.

### `set_pos` — SQLSetPos

Syntax:

> ```cpp
> SQLRETURN SQLSetPos(
>       SQLHSTMT        StatementHandle,
>       SQLSETPOSIROW   RowNumber,
>       SQLUSMALLINT    Operation,
>       SQLUSMALLINT    LockType);
> ```

Returns:

> SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_NEED\_DATA, SQL\_STILL\_EXECUTING, SQL\_ERROR, or SQL\_INVALID\_HANDLE.

SQLSTATE rows this slice depends on (verbatim):

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 24000 | Invalid cursor state | The *StatementHandle* was in an executed state, but no result set was associated with the *StatementHandle*. (DM) A cursor was open on the *StatementHandle*, but **SQLFetch** or **SQLFetchScroll** had not been called. A cursor was open on the *StatementHandle*, and **SQLFetch** or **SQLFetchScroll** had been called, but the cursor was positioned before the start of the result set or after the end of the result set. The argument *Operation* was SQL\_DELETE, SQL\_REFRESH, or SQL\_UPDATE, and the cursor was positioned before the start of the result set or after the end of the result set. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. This asynchronous function was still executing when the SQLSetPos function was called. (DM) The specified *StatementHandle* was not in an executed state. The function was called without first calling **SQLExecDirect**, **SQLExecute**, or a catalog function. (DM) An asynchronously executing function (not this one) was called for the *StatementHandle* and was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for the *StatementHandle* and returned SQL\_NEED\_DATA. This function was called before data was sent for all data-at-execution parameters or columns. (DM) The driver was an ODBC *2.x* driver, and **SQLSetPos** was called for a *StatementHandle* after **SQLFetch** was called. |
| HY090 | Invalid string or buffer length | The *Operation* argument was SQL\_UPDATE, a data value was a null pointer, and the column length value was not 0, SQL\_DATA\_AT\_EXEC, SQL\_COLUMN\_IGNORE, SQL\_NULL\_DATA, or less than or equal to SQL\_LEN\_DATA\_AT\_EXEC\_OFFSET. The *Operation* argument was SQL\_UPDATE; a data value was not a null pointer; the C data type was SQL\_C\_BINARY or SQL\_C\_CHAR; and the column length value was less than 0 but not equal to SQL\_DATA\_AT\_EXEC, SQL\_COLUMN\_IGNORE, SQL\_NTS, or SQL\_NULL\_DATA, or less than or equal to SQL\_LEN\_DATA\_AT\_EXEC\_OFFSET. The value in a length/indicator buffer was SQL\_DATA\_AT\_EXEC; the SQL type was either SQL\_LONGVARCHAR, SQL\_LONGVARBINARY, or a long data source-specific data type; and the SQL\_NEED\_LONG\_DATA\_LEN information type in **SQLGetInfo** was "Y". |
| HY092 | Invalid attribute identifier | (DM) The value specified for the *Operation* argument was invalid. (DM) The value specified for the *LockType* argument was invalid. The *Operation* argument was SQL\_UPDATE or SQL\_DELETE, and the SQL\_ATTR\_CONCURRENCY statement attribute was SQL\_ATTR\_CONCUR\_READ\_ONLY. |
| HY107 | Row value out of range | The value specified for the argument *RowNumber* was greater than the number of rows in the rowset. |
| HY109 | Invalid cursor position | The cursor associated with the *StatementHandle* was defined as forward-only, so the cursor could not be positioned within the rowset. See the description for the SQL\_ATTR\_CURSOR\_TYPE attribute in **SQLSetStmtAttr**. The *Operation* argument was SQL\_UPDATE, SQL\_DELETE, or SQL\_REFRESH, and the row identified by the *RowNumber* argument had been deleted or had not been fetched. (DM) The *RowNumber* argument was 0, and the *Operation* argument was SQL\_POSITION.**SQLSetPos** was called after **SQLBulkOperations** was called and before **SQLFetchScroll** or **SQLFetch** was called. |
| HYC00 | Optional feature not implemented | The driver or data source does not support the operation requested in the *Operation* argument or the *LockType* argument. |

Applicable argument rules (verbatim):

> The *RowNumber* argument specifies the number of the row in the rowset on which to perform the operation specified by the *Operation* argument. If *RowNumber* is 0, the operation applies to every row in the rowset. *RowNumber* must be a value from 0 to the number of rows in the rowset.

> Note
>
> In the C language, arrays are 0-based and the *RowNumber* argument is 1-based. For example, to update the fifth row of the rowset, an application modifies the rowset buffers at array index 4 but specifies a *RowNumber* of 5.

> *Operation* [Input] Operation to perform:
>
> SQL\_POSITION SQL\_REFRESH SQL\_UPDATE SQL\_DELETE

> *LockType* [Input] Specifies how to lock the row after performing the operation specified in the *Operation* argument.
>
> SQL\_LOCK\_NO\_CHANGE SQL\_LOCK\_EXCLUSIVE SQL\_LOCK\_UNLOCK

> If the *RowNumber* argument is 0, the driver performs the operation specified in the *Operation* argument for every row in the rowset that has a value of SQL\_ROW\_PROCEED in its field in the row operation array pointed to by SQL\_ATTR\_ROW\_OPERATION\_PTR statement attribute. This is a valid value of the *RowNumber* argument for an *Operation* argument of SQL\_DELETE, SQL\_REFRESH, or SQL\_UPDATE, but not SQL\_POSITION. **SQLSetPos** with an *Operation* of SQL\_POSITION and a *RowNumber* equal to 0 will return SQLSTATE HY109 (Invalid cursor position).

### `SQLSETPOSIROW` width (Windows SDK evidence)

The Syntax block above declares `RowNumber` as `SQLSETPOSIROW`.
`docs/audits/ffi/agreed-findings.md` ledger line 76 records the Windows SDK
verification: "`sqlext.h` uses `SQLSETPOSIROW` = `SQLULEN` (`UINT64` on
`_WIN64`)". In the Windows SDK, `sqlext.h` declares
`typedef SQLULEN SQLSETPOSIROW;` and `sqltypes.h` declares `SQLULEN` as
`UINT64` on `_WIN64` (an unsigned 64-bit integer). On this 64-bit-only driver
`SQLULEN` is `usize` (`sdk/src/odbc/mod.rs`), so `SQLSETPOSIROW` is `usize`
and a 16-bit `SQLUSMALLINT` parameter truncates `RowNumber` values above
65,535. (The tester sandbox cannot read the installed Windows Kits headers;
the coder and reviewer confirm the typedefs in `sqlext.h`/`sqltypes.h`.)

The validation order is the one already recorded in
`docs/test-specs/phase-9/sqlsetpos.md` and implemented in
`sdk/src/odbc/ffi/statement.rs` (`set_pos`, steps 1-10). Step 6 is the rowset
bounds check (`HY107`); it precedes step 8 (read-only concurrency `HY092`) and
step 9 (unsupported operation/lock `HYC00`).

### Export control (ADR 0020)

ADR 0020 decision 1: "`flex_odbc_setup.dll` keeps exactly `ConfigDSN` and
`ConfigDSNW`". Its Context records that the setup DLL exports exactly
`ConfigDSN` and `ConfigDSNW`, `scripts/test.ps1` asserts it, and
`sdk/abi-tests/tests/setup_exports.rs` loads both; `ConfigDriver` remains not
exported. The driver's export surface is
`sdk/abi-tests/exported-symbols.txt` (the single source for
`sdk/abi-tests/tests/export_table.rs`, `scripts/test.ps1`,
`scripts/check-docs-export-surface.ps1`, and client-simulator).

## Decision sources

- ODBC reference: `SQLSetPos` Syntax, Returns, SQLSTATE table, and RowNumber /
  Operation / LockType rules above. The reference decides behavior and
  SQLSTATEs; no capture applies.
- ADR 0020 decision 1 and Context: the setup DLL exports exactly `ConfigDSN`
  and `ConfigDSNW`, and no `ConfigDriver`.
- ADR 0005 decision 13: the Win32 adapters live beside the setup engine in
  `sdk/src/setup_engine/dialog.rs`, `setup/src/confirm.rs`, and
  `setup/src/installer.rs`.
- `docs/audits/ffi/agreed-findings.md`: G5-3, G5-4, G5-13, G5-14, G5-19, G5-20,
  G5-22, G5-24, G5-25, G5-26, G5-28, and the dialog path of G5-2; ledger line
  76 (`SQLSETPOSIROW` = `SQLULEN` = `UINT64` on `_WIN64`); the suggested
  implementation order (G5-22 + 3 + 4 + 13; G5-20 + 25 + 19; G5-28 + 24 + 14).
- `sdk/src/platform.rs`: `current_module_dir` already obtains a module handle
  with `GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS |
  GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT, anchor as *const () as *const
  u16, &mut module)`; the dialog's `dialog_module_handle` uses the same flags
  anchored on `window_proc`.
- Win32 semantics: `GetMessageW` returns 0 for `WM_QUIT` (with the exit code
  in `msg.wParam`) and -1 on error; `PostQuitMessage` posts a thread-queue
  `WM_QUIT`; `RegisterClassW` returns 0 with `GetLastError() ==
  ERROR_CLASS_ALREADY_EXISTS` (1410) when the class exists for that `HINSTANCE`;
  `UnregisterClassW` fails while windows of the class exist; `GWLP_USERDATA`
  is the per-window pointer slot.
- `docs/test-specs/phase-9/sqlsetpos.md`: the SQLSetPos behavior and validation
  order this slice preserves. Its line 241 parenthetical that `SQLSETPOSIROW`
  is `SQLUSMALLINT` is superseded by the Windows SDK evidence above; this spec
  is authoritative for the type.

## Defect summary

- G5-3: `window_proc` (`sdk/src/setup_engine/dialog.rs:1709`) is an
  `unsafe extern "system" fn` that runs handlers with no `catch_unwind`. A
  panic in a handler unwinds across the `extern "system"` boundary and aborts
  the process.
- G5-4: `window_proc` never clears `GWLP_USERDATA`. The message loop's teardown
  frees the boxed `DialogState`, leaving a dangling pointer in the window; a
  message delivered during teardown (or from a re-entrant call) dereferences
  freed memory.
- G5-13: `DialogState` is `Box`ed, stored in `GWLP_USERDATA`, and handlers take
  `&mut DialogState` from the raw pointer while `state` is also borrowed in
  `run`. The handlers can re-enter through `DestroyWindow` (`WM_DESTROY`) and
  `MessageBoxW` (which pumps messages); a Rust `&mut` or `RefCell` borrow held
  across either call is aliasing UB or a borrow panic. The brief requires one
  `Box::into_raw`, `Cell`/`RefCell` re-entrant fields, `&DialogState` handlers,
  and no borrow held across `DestroyWindow`/`MessageBoxW`, with
  `Box::from_raw` after the loop.
- G5-14: `run()` (`dialog.rs:911`) does not guard `init_ui` (`dialog.rs:1162`)
  or the message-loop body. A panic in either aborts (unwind out of `run` with
  the `Box` leaked and the window/class alive) instead of returning a cancel
  outcome with an inline "internal error" status. Also, `decode_driver_ansi`
  and `decode_driver_wide` (`setup/src/ffi.rs:188`, `:201`) are safe functions
  that dereference raw pointers; they must be `unsafe fn` with `# Safety`.
- G5-24: the message loop treats `GetMessageW` result `<= 0` as a normal break
  (`dialog.rs:992-995`). A `WM_QUIT` is swallowed instead of re-posted with its
  `wParam`; a `GetMessageW` error (-1) is treated like a normal exit rather
  than an error/cancel.
- G5-28: `SQLAllocHandle(SQL_HANDLE_ENV)` (`sdk/src/odbc/ffi/allocation.rs:34-49`)
  allocates an env token before `establish_sidecar()`. A panic is caught by
  `guard_with_handle` (`common.rs`) and returns `SQL_ERROR`, but the freshly
  allocated env token is never freed. The same hazard exists in the DBC arm
  (`allocation.rs:50-65` → `connect.rs:291-349`): a panic after
  `handles::alloc_dbc` leaks the DBC token.
- G5-19: `SQLSetPos` and `set_pos` take `row_number: SQLUSMALLINT`
  (`statement.rs:2768`, `:3147`), but the reference declares `SQLSETPOSIROW`
  (`SQLULEN`, 64-bit on Windows x64). A 64-bit `RowNumber` is truncated; e.g.
  `0x1_0001` becomes row 1 and can update/delete the wrong row instead of
  returning `HY107`.
- G5-20: `fetch_forward_only` (`statement.rs:3197-3201`) carries a stray
  `#[unsafe(no_mangle)]` and is exported from the driver DLL even though it is
  a private helper. The current `scripts/test.ps1` check and
  `export_table.rs` filter to `SQL*`, so the stray export is invisible.
- G5-25: the setup DLL has no `.def` file pinning its exports; it relies on
  rustc's automatic export of `#[no_mangle]` symbols. Both `scripts/test.ps1`
  and `setup_exports.rs` filter to `Config*`, so any other stray export is
  invisible.
- G5-22: the dialog registers its window class once per process with a fixed
  name (`"FlexOdbcSetupDialog"`, `dialog.rs:1133`) and
  `GetModuleHandleW(null)` (`dialog.rs:1138-1152`), ignoring the
  `RegisterClassW` return. If both `flex_odbc.dll` (driver host) and
  `flex_odbc_setup.dll` load the dialog code in one process, the first
  registration wins and the second module's `CreateWindowExW` receives the
  first module's class procedure, whose code can be in a different module;
  the class is also never unregistered, so the class outlives the module.
- G5-26: the class registration ignores the atom and
  `ERROR_CLASS_ALREADY_EXISTS`, and never calls `UnregisterClassW` after
  `DestroyWindow`. `CreateWindowExW` is passed `GetModuleHandleW(null)`
  instead of the DLL's own `HINSTANCE`.

## Required behavior

### Part 1 — dialog panic containment and lifetime (G5-3, G5-4, G5-13, G5-24, G5-14)

1. `window_proc` wraps its dispatch body in
   `std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| ...))`.
   - On a panic: set the state's `Cell` panic/done flags, clear
     `GWLP_USERDATA` (`SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0)`), destroy the
     window if `IsWindow(hwnd)`, and return 0. The panic path must not borrow
     any `RefCell` field of the state (a panic raised while a handler holds a
     borrow must not double-panic into an abort); it may touch only `Cell`
     fields, `SetWindowLongPtrW`, `IsWindow`, and `DestroyWindow`.
   - On a normal dispatch, return the handler/`DefWindowProcW` result and leave
     `GWLP_USERDATA` set.
2. Declare an RAII guard (`DialogWindowGuard` or equivalent) after the state is
   cleared into `GWLP_USERDATA`; its `Drop` clears `GWLP_USERDATA`, destroys
   the window if `IsWindow`, and unregisters the class when owned. On the
   normal path the guard is disarmed/released after `run`'s explicit teardown
   so cleanup runs exactly once; on unwind it performs the cleanup. The guard
   clears `GWLP_USERDATA` before calling `DestroyWindow`, so a re-entrant
   `WM_DESTROY` sees a null pointer.
3. One `Box::into_raw` stores the state; `Box::from_raw` runs after the
   message loop (and after a caught panic) so the state is dropped exactly
   once. `DialogState` uses interior mutability for re-entrant fields (`Cell`
   for `done`/`panicked`/outcome flags and `RefCell` for the model, tester, and
   enumerator). Handlers take `&DialogState`, not `&mut DialogState`.
4. No borrow of any `RefCell` field is held across `DestroyWindow` or
   `MessageBoxW` (or any call that can pump messages/re-enter `window_proc`).
   In particular `finish` sets the outcome/done flags and then destroys the
   window outside any borrow; `submit` copies the error text out under a short
   borrow and calls `MessageBoxW` after releasing it.
5. `init_ui` and the message-loop body are guarded so a panic does not unwind
   out of `run`: it sets the outcome to `state.model.cancel()`, sets the inline
   status to `INTERNAL_ERROR_STATUS` (`"Internal error: the dialog could not
   continue"`) on the status control when it exists (and in the model), clears
   `GWLP_USERDATA`, destroys the window, unregisters the class when owned,
   drops the state once, and returns `DialogOutcome::Cancel`.
6. `WM_QUIT` handling: when `GetMessageW` returns 0, re-post
   `PostQuitMessage(message.wParam as i32)` and break; `run` returns the
   pending outcome or `DialogOutcome::Cancel`. When `GetMessageW` returns -1,
   treat it as an error: set the inline `INTERNAL_ERROR_STATUS`, do not re-post
   a quit, break, and return `DialogOutcome::Cancel`.
7. `decode_driver_ansi` and `decode_driver_wide` in `setup/src/ffi.rs` become
   `unsafe fn` with a `# Safety` section stating that the pointer must be null
   or a valid NUL-terminated string/list readable up to the bound. Their
   callers (`run_ansi`, `run_wide`) call them in `unsafe` blocks. No other
   callers exist.

### Part 2 — allocation rollback (G5-28)

1. `SQLAllocHandle(SQL_HANDLE_ENV)` frees the freshly allocated env token if
   `establish_sidecar()` panics or returns an error (a scope guard or an inner
   `catch_unwind` that frees before returning `SQL_ERROR`). On success the
   token is committed to `*output_handle`.
2. The DBC arm (through `alloc_connect`) frees the freshly allocated DBC token
   if a panic occurs after `handles::alloc_dbc` and before the handle is
   committed to `*output_handle`. The parent environment's connection set is
   left without the token, so `SQLFreeHandle(SQL_HANDLE_ENV)` still succeeds.
3. The existing `guard_with_handle` behavior is unchanged: the ODBC boundary
   still converts a caught panic to `SQL_ERROR` (with `HY000` on a parent that
   has diagnostics). The rollback guard runs during unwinding inside the
   closure, before `guard_with_handle` returns.

### Part 3 — `SQLSETPOSIROW` width, export control (G5-19, G5-20, G5-25)

1. Add `pub type SQLSETPOSIROW = SQLULEN;` in `sdk/src/odbc/mod.rs` beside the
   existing `SQLULEN`/`SQLUSMALLINT` aliases.
2. Change `SQLSetPos` (`sdk/src/odbc/ffi/statement.rs:3147`) to
   `pub unsafe extern "system" fn SQLSetPos(statement_handle: SQLHSTMT,
   row_number: SQLSETPOSIROW, operation: SQLUSMALLINT, lock_type:
   SQLUSMALLINT) -> SQLRETURN`, and `set_pos` (`:2768`) to take
   `row_number: SQLSETPOSIROW`. Internally `row_number` is `usize`; replace
   `usize::from(row_number)` with `row_number` and keep the 1-based to 0-based
   `row_number - 1` after the `row_number == 0` check. Validation order
   (steps 1-10, including step 6 `HY107` before step 8 `HY092` and step 9
   `HYC00`) is unchanged.
3. Remove `#[unsafe(no_mangle)]` from the private `fetch_forward_only`
   (`statement.rs:3197-3201`); keep the function and its doc comment.
4. Add `setup/flex_odbc_setup.def`:
   ```
   LIBRARY flex_odbc_setup
   EXPORTS
       ConfigDSN
       ConfigDSNW
   ```
   Add `setup/build.rs` that prints
   `cargo:rerun-if-changed=flex_odbc_setup.def` and
   `cargo:rustc-cdylib-link-arg=/DEF:<absolute path to flex_odbc_setup.def>`.
   The built `flex_odbc_setup.dll` exports exactly `ConfigDSN` and `ConfigDSNW`
   (no ordinal-only exports, no other names). The coder verifies the actual PE
   export table; if rustc's automatic `/EXPORT` directives add any other
   symbol, the coder adjusts the link (for example by also passing
   `/NODEFAULTLIB`-independent export control or by removing the redundant
   automatic exports) until the PE export table is exactly those two.
5. `scripts/test.ps1` drops the `Where-Object { $_ -like 'SQL*' }` driver
   filter (`:589`) and the `Where-Object { $_ -like 'Config*' }` setup filter
   (`:623`), comparing the full export tables to `exported-symbols.txt` and to
   `ConfigDSN`/`ConfigDSNW` respectively. The existing release/test-seam
   checks stay.

### Part 4 — per-module class registration (G5-22, G5-26)

1. Add `dialog_module_handle() -> HINSTANCE` in
   `sdk/src/setup_engine/dialog.rs`: call
   `GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS |
   GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT, window_proc as *const () as
   *const u16, &mut module)` and return the module handle. No
   `GetModuleHandleW(null)` for the dialog class.
2. Register the class per `run`, not once per process, with a per-module class
   name derived from the module handle (for example
   `FlexOdbcSetupDialog_<hex HINSTANCE>`). Check the `RegisterClassW` atom:
   - nonzero → the class is owned; unregister it with `UnregisterClassW(name,
     hinstance)` after `DestroyWindow` (normal teardown and unwind);
   - zero with `GetLastError() == ERROR_CLASS_ALREADY_EXISTS` → reuse the
     existing class (not owned; do not unregister it);
   - zero with any other error → return a registration error; `run` returns
     `DialogOutcome::Cancel` without creating a window.
3. Pass `hinstance = dialog_module_handle()` to `CreateWindowExW` (both the
   `hInstance` argument and the class registration). The class name buffer
   must stay alive through `CreateWindowExW` and `UnregisterClassW` (per-run
   `Vec<u16>`/`OnceLock` per handle, not a single global fixed name).
4. `UnregisterClassW` runs only after the window is destroyed (`IsWindow` is
   false), and only for an owned registration.

## Scenarios

One line per test; every test is a host test, not a `ScenarioDefinition`. No
test shows a window: the dialog tests use a test-only headless hook that skips
`ShowWindow`, `SetForegroundWindow`, and focus, and creates hidden windows
(`CreateWindowExW` without `ShowWindow`). Each dialog test runs on its own
thread and drains its thread message queue at the end.

Unit — `cargo test -p flex-odbc --lib -- --test-threads=1`:

- Part 1 (`sdk/src/setup_engine/dialog.rs`): `window_proc_contains_a_panic_and_clears_user_data` — a hidden window with a test wrapper proc records `GWLP_USERDATA` on `WM_DESTROY` and forwards to `window_proc`; with `GWLP_USERDATA` set and `TestPanic::WindowProc` armed, `SendMessageW(hwnd, WM_CLOSE, 0, 0)` returns 0 (no unwind crosses the boundary), the recorded `WM_DESTROY` user data is 0, `IsWindow(hwnd)` is 0, and the state's `panicked`/`done` cells are true.
- Part 1 (`dialog.rs`): `window_proc_normal_dispatch_keeps_user_data` — `SendMessageW(hwnd, WM_APP, 0, 0)` dispatches normally (no panic), returns the `DefWindowProcW` result, `GWLP_USERDATA` still equals the state pointer, and the window still exists.
- Part 1 (`dialog.rs`): `dialog_guard_clears_user_data_and_destroys_on_unwind` — a hidden window with the recording wrapper proc; set `GWLP_USERDATA`, create the guard, panic inside `catch_unwind(AssertUnwindSafe(...))`; the panic is caught, the recorded `WM_DESTROY` user data is 0, `IsWindow(hwnd)` is 0, and the class is unregistered when owned.
- Part 1 (`dialog.rs`): `dialog_guard_clears_user_data_on_normal_path` — the same setup without a panic; dropping/releasing the guard clears `GWLP_USERDATA` before `DestroyWindow` (recorded 0) and leaves `IsWindow(hwnd)` 0.
- Part 1 (`dialog.rs`): `run_returns_cancel_and_clears_user_data_after_wm_close` — headless `run` with `TestScript::Close` (posts `WM_CLOSE` after init) returns `DialogOutcome::Cancel`; the teardown probe records `GWLP_USERDATA == 0` before the window is destroyed, `IsWindow` is 0, and the class is unregistered.
- Part 1 (`dialog.rs`): `init_ui_panic_sets_inline_internal_error_status_and_cancels` — `TestPanic::InitUi` (injected at the end of `init_ui`, after the status control exists); headless `run` returns `DialogOutcome::Cancel`, the recorded status control text equals `INTERNAL_ERROR_STATUS`, `GWLP_USERDATA` was cleared, the window is destroyed, and the class is unregistered.
- Part 1 (`dialog.rs`): `message_loop_panic_sets_inline_internal_error_status_and_cancels` — `TestPanic::LoopBody` (injected in the loop body after a message is dispatched); headless `run` returns `DialogOutcome::Cancel`, the status control text equals `INTERNAL_ERROR_STATUS`, `GWLP_USERDATA` was cleared, the window is destroyed, and the class is unregistered.
- Part 1 (`dialog.rs`): `message_loop_reposts_wm_quit_with_its_wparam` — headless `run` with `TestScript::QuitWith(7)` (posts `WM_QUIT` with `wParam = 7`); `run` returns `DialogOutcome::Cancel`, and a following `PeekMessageW(..., PM_REMOVE)` returns a `WM_QUIT` with `wParam == 7` (the loop re-posted it); the window and class are cleaned up.
- Part 1 (`dialog.rs`): `get_message_error_is_a_cancel_not_a_normal_exit` — `TestPanic::GetMessageError` makes the next `GetMessageW` return -1; headless `run` returns `DialogOutcome::Cancel`, the status control text equals `INTERNAL_ERROR_STATUS`, `PeekMessageW(PM_REMOVE)` returns 0 (no `WM_QUIT` posted), and the window/class are cleaned up.
- Part 1 (`dialog.rs`): `finish_destroys_the_window_without_holding_a_state_borrow` — a hidden window with `DialogState` in `GWLP_USERDATA`; `finish(hwnd, &state, DialogOutcome::Cancel)` completes without a borrow panic, `WM_DESTROY` runs synchronously and sets `done`, `IsWindow(hwnd)` is 0, and `state.outcome` is `Some(Cancel)`.
- Part 1 (`dialog.rs`): `submit_error_shows_message_box_without_holding_a_state_borrow` — the test-only `show_message` hook re-enters `window_proc` (for example `SendMessageW(hwnd, WM_SIZE, 0, 0)`) and borrows the model; submitting invalid input records the error text and returns without a borrow panic or double borrow; the hook returns `IDOK`.
- Part 1 (`dialog.rs`): `dialog_state_drops_exactly_once_after_the_loop` — a test-only drop probe counts `DialogState` drops; two headless scripted-close `run` calls increment the count by exactly 2 (one per run, no leak, no double drop).
- Part 4 (`dialog.rs`): `dialog_class_registers_and_unregisters_twice` — the headless class helper registers the per-module class, `GetClassInfoExW(hinstance, name)` succeeds, `UnregisterClassW` succeeds, `GetClassInfoExW` fails; the sequence succeeds a second time (no window is created or shown).
- Part 4 (`dialog.rs`): `dialog_class_reuses_an_already_registered_class` — pre-register the class for the module handle; the helper returns a not-owned registration without error; after the helper's cleanup the class is still registered (`GetClassInfoExW` succeeds); a later `UnregisterClassW` by the test removes it.
- Part 4 (`dialog.rs`): `dialog_class_registration_reports_a_non_exists_failure` — the class helper with an invalid (empty) name returns an error, and `run` with a registration error returns `DialogOutcome::Cancel` without creating a window.
- Part 4 (`dialog.rs`): `dialog_class_names_are_per_module_handle` — two distinct module handles (`GetModuleHandleW(null)` and `GetModuleHandleW("kernel32.dll")` or a second module handle) produce different class names; both classes register concurrently without `ERROR_CLASS_ALREADY_EXISTS`; both unregister.
- Part 4 (`dialog.rs`): `dialog_class_uses_the_module_handle_of_window_proc` — `dialog_module_handle()` equals `GetModuleHandleExW(FROM_ADDRESS | UNCHANGED_REFCOUNT, window_proc address)` and `GetClassInfoExW(dialog_module_handle(), class_name)` succeeds after registration.
- Part 4 (`dialog.rs`): `run_registers_and_unregisters_the_class_around_the_loop` — two headless scripted-close runs; each run's captured window has `GWLP_HINSTANCE == dialog_module_handle()`, the class exists during the loop and is absent after `run` returns, and the second run succeeds.
- Part 2 (`sdk/src/odbc/ffi/allocation.rs`): `alloc_handle_env_frees_the_token_when_establish_panics` — with the test-only establish-panic hook armed, `SQLAllocHandle(SQL_HANDLE_ENV, SQL_NULL_HANDLE, &mut handle)` returns `SQL_ERROR`, leaves `handle` null, and leaves `handles::live_handles()` at its pre-call value (no leaked env token).
- Part 2 (`allocation.rs`): `alloc_handle_dbc_frees_the_token_when_alloc_connect_panics` — on `config_failed_environment()`, with the test-only panic-after-`alloc_dbc` hook armed, `SQLAllocHandle(SQL_HANDLE_DBC, env, &mut dbc)` returns `SQL_ERROR`, leaves `dbc` null, leaves `handles::live_handles()` at its pre-call value, and a following `SQLFreeHandle(SQL_HANDLE_ENV, env)` returns `SQL_SUCCESS` (no leaked child).
- Part 3 (`sdk/src/odbc/ffi/statement.rs`): `sqlsetposirow_is_sqlulen_and_64_bit` — `size_of::<SQLSETPOSIROW>() == size_of::<SQLULEN>() == 8` on this 64-bit platform.
- Part 3 (`statement.rs`): `set_pos_accepts_a_row_number_wider_than_16_bits` — a direct `set_pos` unit call (or the existing statement unit-test harness) with `row_number = 0x1_0001` returns `SQL_ERROR`/`HY107` and leaves the row status untouched, where a `u16` parameter would truncate to row 1; the existing set-pos unit tests remain green.

ABI — `cargo test -p flex-odbc-abi-tests -- --test-threads=1`:

- Part 3 (`sdk/abi-tests/tests/statement.rs`): `set_pos_row_number_is_64_bit_and_out_of_range_is_hy107` — `with_mock_env("set-pos", &[], ...)`; static cursor, `SQL_ATTR_CONCURRENCY = SQL_CONCUR_LOCK`, `SQL_ATTR_ROW_ARRAY_SIZE = 65_535`, `SQL_ATTR_ROW_STATUS_PTR` to a 65,535-element `SQL_ROW_NOROW` array, execute a query, `SQLFetchScroll(SQL_FETCH_NEXT, 0)` succeeds; `set_pos(stmt, 0x1_0001usize, SQL_DELETE, SQL_LOCK_NO_CHANGE)` returns `SQL_ERROR` with `HY107` on the statement and leaves the row status array unchanged (not `SQL_ROW_DELETED`); a following `set_pos(stmt, 1usize, SQL_DELETE, SQL_LOCK_NO_CHANGE)` returns `SQL_SUCCESS` and sets status element 0 to `SQL_ROW_DELETED` (positive control).
- Part 3 (`sdk/abi-tests/tests/export_table.rs`): `exports_match_the_checked_in_list` (modified) — compares the DLL's full PE export table to `exported-symbols.txt`; a release DLL (`flex_odbc.dll`) may export only the checked-in list (no `FlexOdbcTest*`, no `fetch_forward_only`); the test DLL (`flex_odbc_test.dll` or a path under `test-dll`) may additionally export exactly `FlexOdbcTestSetTrustRoots` and `FlexOdbcTestClearTrustRoots`; any other name fails as unexpected.
- Part 3 (`export_table.rs`): `test_seam_exports_are_allowed_only_for_the_test_dll` — pure helper test: release path + `FlexOdbcTestSetTrustRoots` → unexpected; release path + `fetch_forward_only` → unexpected; test path + the two seam names → allowed; test path + `FlexOdbcTestOther` → unexpected.
- Part 3 (`sdk/abi-tests/tests/setup_exports.rs`): `setup_dll_exports_exactly_config_dsn_and_config_dsnw` — parse the setup DLL's PE export names and assert the set is exactly `["ConfigDSN", "ConfigDSNW"]` (2 names; `ConfigDriver` and any other symbol absent).
- Part 3 (`setup_exports.rs`, existing): `loads_config_dsn_and_config_dsnw`, `config_driver_is_not_exported`, `invalid_request_posts_an_installer_error`, `high_code_falls_back_to_general` remain green.

SDK conformance — `cargo test -p flex-odbc-test-harness --test statement_set_pos -- --test-threads=1`:

- Part 3 (`test-harness/tests/statement_set_pos.rs`): the `set_pos` helper's `row_number` parameter changes from `SQLUSMALLINT` to `SQLSETPOSIROW` (`usize`/`SQLULEN`) to match the new signature; all existing tests remain green regression pins (`set_pos_row_number_beyond_rowset_is_hy107`, `set_pos_delete_then_refresh_is_hy109`, etc.).

## Expected outcomes

| Call / test | Return | SQLSTATE | Handle | Match |
| --- | --- | --- | --- | --- |
| `window_proc` panic | 0 from `SendMessageW`; no unwind | n/a | n/a | n/a |
| `window_proc` panic `GWLP_USERDATA` at `WM_DESTROY` | 0 | n/a | n/a | n/a |
| `window_proc` panic window | destroyed (`IsWindow` 0) | n/a | n/a | n/a |
| `window_proc` normal dispatch | `DefWindowProcW` result; `GWLP_USERDATA` unchanged | n/a | n/a | n/a |
| guard unwind | `GWLP_USERDATA` 0 at `WM_DESTROY`; window destroyed | n/a | n/a | n/a |
| guard normal drop | `GWLP_USERDATA` 0 at `WM_DESTROY`; window destroyed | n/a | n/a | n/a |
| headless `run` + `WM_CLOSE` | `DialogOutcome::Cancel`; `GWLP_USERDATA` 0; window/class cleaned | n/a | n/a | n/a |
| `init_ui` panic | `DialogOutcome::Cancel`; status text `INTERNAL_ERROR_STATUS` | n/a | n/a | n/a |
| message-loop panic | `DialogOutcome::Cancel`; status text `INTERNAL_ERROR_STATUS` | n/a | n/a | n/a |
| `WM_QUIT` with `wParam` 7 | `DialogOutcome::Cancel`; `WM_QUIT` re-posted with `wParam` 7 | n/a | n/a | n/a |
| `GetMessageW` -1 | `DialogOutcome::Cancel`; status text `INTERNAL_ERROR_STATUS`; no `WM_QUIT` | n/a | n/a | n/a |
| `finish` re-entrant `WM_DESTROY` | no borrow panic; `done` true; window destroyed | n/a | n/a | n/a |
| `submit` error `MessageBoxW` re-entry | no borrow panic; error text shown | n/a | n/a | n/a |
| two scripted runs | drop probe increments by 2 | n/a | n/a | n/a |
| class register/unregister twice | succeeds twice; class absent after unregister | n/a | n/a | n/a |
| class already exists | reused, not owned, still registered after cleanup | n/a | n/a | n/a |
| class registration with invalid name | error; `run` returns `DialogOutcome::Cancel` | n/a | n/a | n/a |
| two module handles | distinct class names; both register | n/a | n/a | n/a |
| `dialog_module_handle()` | equals `GetModuleHandleExW(FROM_ADDRESS, window_proc)` | n/a | n/a | n/a |
| `run` window `GWLP_HINSTANCE` | equals `dialog_module_handle()`; class unregistered after `run` | n/a | n/a | n/a |
| `SQLAllocHandle(ENV)` with establish panic | `SQL_ERROR`; output null; `live_handles()` unchanged | n/a (no parent handle) | n/a | n/a |
| `SQLAllocHandle(DBC)` with post-alloc panic | `SQL_ERROR`; output null; `live_handles()` unchanged; `SQLFreeHandle(ENV)` `SQL_SUCCESS` | n/a | n/a | n/a |
| `SQLSetPos(stmt, 0x1_0001, SQL_DELETE, SQL_LOCK_NO_CHANGE)` | `SQL_ERROR` | `HY107` | STMT | n/a |
| row status element 0 after the `0x1_0001` delete | unchanged (not `SQL_ROW_DELETED`) | n/a | n/a | n/a |
| `SQLSetPos(stmt, 1, SQL_DELETE, SQL_LOCK_NO_CHANGE)` (positive control) | `SQL_SUCCESS` | none | STMT | n/a |
| row status element 0 after the row-1 delete | `SQL_ROW_DELETED` | n/a | n/a | n/a |
| release driver export table | exactly `exported-symbols.txt`; no test seams | n/a | n/a | n/a |
| test driver export table | `exported-symbols.txt` + the two known test seams | n/a | n/a | n/a |
| setup DLL export table | exactly `ConfigDSN`, `ConfigDSNW` | n/a | n/a | n/a |
| `SQLSetPos` ABI type | `SQLSETPOSIROW` = `SQLULEN` = 8 bytes | n/a | n/a | n/a |

## Replay plan

- `DriverApi` methods needed: none new. No `ScenarioDefinition` is added, so no
  P/Invoke wrapper (`Odbc32.cs`) or `ScenarioContext` change is needed.
- Replay test location and scenario filter: unit tests in
  `sdk/src/setup_engine/dialog.rs`, `sdk/src/odbc/ffi/allocation.rs`,
  `sdk/src/odbc/ffi/statement.rs`; ABI tests in
  `sdk/abi-tests/tests/export_table.rs`, `sdk/abi-tests/tests/setup_exports.rs`,
  and `sdk/abi-tests/tests/statement.rs`; SDK conformance regression pins in
  `test-harness/tests/statement_set_pos.rs`. No scenario filter.
  `REQUIRED_SCENARIOS`, the golden `replayable_scenarios_are_the_expected_set`,
  and the `PENDING_REPLAY` table are unchanged. The SQL Server baseline tool is
  not run.
- `PENDING_REPLAY` entries this spec adds or removes: none.
- Captured SQL: none. No SQL Server capture applies to this slice (Win32 dialog
  lifetime, handle rollback, ABI width, PE exports, class registration). No
  `tools/sqlserver-baseline/Scenarios/` file changes; no query case changes.
- Assertions: `catch_unwind` return values, `GWLP_USERDATA` recorded on
  `WM_DESTROY`, `IsWindow`, `PeekMessageW` `WM_QUIT`/`wParam`, status control
  text, `handles::live_handles()`, `SQLFreeHandle` return codes, `SQLGetDiagRec`
  SQLSTATEs (`HY107`), row status array elements, PE export-name sets,
  `GetClassInfoExW`, `GetWindowLongPtrW(GWLP_HINSTANCE)`, and drop counts.
  `step_matches` is not used.
- Outcome for every scenario: no scenario is a baseline case. Every scenario is
  a host test whose replay class is `replay: n/a`, `portability: n/a`.
  - RED before implementation, by seam/behavior: the two `allocation.rs`
    rollback tests (`live_handles()` increases and `SQLFreeHandle(ENV)` is
    `HY010` before the guard); the `SQLSetPos` ABI test and the `statement.rs`
    width test (`0x1_0001` truncates to 1 before the signature change); the
    full-table `exports_match_the_checked_in_list` (fails on
    `fetch_forward_only` and on `FlexOdbcTest*` in a test DLL) and
    `setup_dll_exports_exactly_config_dsn_and_config_dsnw` (if the current DLL
    has extra exports); the dialog panic/guard/loop tests. The panic-injection
    tests require the `catch_unwind` containment to exist before the hook
    fires: an injected panic in an unguarded `window_proc` unwinds out of
    `extern "system"` and aborts the test binary. The coder lands the
    `catch_unwind`/guard together with the `TestPanic` seam and does not run
    the panic-injection tests against an unguarded `window_proc`.
  - GREEN before implementation, regression pins: `loads_config_dsn_and_config_dsnw`,
    `config_driver_is_not_exported`, `invalid_request_posts_an_installer_error`,
    `high_code_falls_back_to_general`, the existing `dialog.rs` tests, the
    existing `statement.rs` set-pos tests, and `test-harness/tests/statement_set_pos.rs`
    (after the helper type update).
- Cross-implementation: no new cross-implementation scenario. The ABI test
  drives the real DLL with the mock sidecar in `set-pos` mode; the dialog tests
  run in-process with hidden windows.

## Test seams the coder must wire

The tests name the smallest surface that pins each behavior. The coder owns the
final shape; if a name changes, the test changes with it. All test-only seams
are `#[cfg(test)]` and cleared at the start/end of each test (thread-local
reset guard).

- `sdk/src/setup_engine/dialog.rs`:
  - `pub(crate) const INTERNAL_ERROR_STATUS: &str = "Internal error: the dialog could not continue";`
  - `DialogState` re-entrant shape: `Cell<bool>` for `done`/`panicked`,
    `RefCell<DialogModel>`/`RefCell<&'a mut dyn ConnectionTester>`/
    `RefCell<&'a mut dyn Enumerator>`, `RefCell<Option<DialogOutcome>>` (or
    `Cell` with a `Copy` outcome); handlers take `&DialogState`.
  - `DialogWindowGuard` (name is the coder's choice) owning the `HWND` and the
    class registration; `Drop` clears `GWLP_USERDATA`, destroys the window if
    `IsWindow`, unregisters an owned class; `disarm()`/`release()` on the
    normal path.
  - `#[cfg(test)] enum TestPanic { None, InitUi, LoopBody, WindowProc, GetMessageError }`
    with `set_test_panic(TestPanic)`; `InitUi` fires at the end of `init_ui`
    (after the status control exists), `LoopBody` fires in the loop body after
    a message dispatch, `WindowProc` fires inside `handle_command` while the
    model borrow is live, and `GetMessageError` makes the next `GetMessageW`
    return -1.
  - `#[cfg(test)] enum TestScript { None, Close, QuitWith(i32) }` with
    `set_test_script(TestScript)`; executed after `init_ui` on the dialog
    thread (`Close` posts `WM_CLOSE`, `QuitWith` calls `PostQuitMessage`).
  - `#[cfg(test)] fn set_headless(bool)` — skips `ShowWindow`,
    `SetForegroundWindow`, and focus calls in `run` and `init_ui`.
  - `#[cfg(test)] fn set_show_message_hook(hook: impl FnOnce(&str) + 'static)`
    — replaces `MessageBoxW` in `submit` for the re-entry test; records the
    text and returns `IDOK`.
  - `#[cfg(test)] fn last_run_probe() -> RunProbe` — records the window's
    `GWLP_USERDATA` at teardown (after the clear, before destroy), whether the
    window is still alive, the status control text at teardown, the
    `GWLP_HINSTANCE` passed to `CreateWindowExW`, and the `DialogState` drop
    count.
  - Class helpers: `dialog_module_handle() -> HINSTANCE`,
    `dialog_class_name(hinstance: HINSTANCE) -> Vec<u16>`, and
    `register_dialog_class(name: &[u16], hinstance: HINSTANCE) ->
    Result<ClassRegistration, ()>` (or equivalent) with
    `ClassRegistration { owned: bool, .. }` and `unregister(self)`;
    `run` uses these and passes `hinstance` to `CreateWindowExW`.
- `sdk/src/odbc/ffi/allocation.rs` and `sdk/src/odbc/connect.rs`:
  - `#[cfg(test)] fn set_panic_after_establish(bool)` checked in the ENV arm
    before `env.establish_sidecar()`.
  - `#[cfg(test)] fn set_panic_after_alloc_dbc(bool)` checked in
    `alloc_connect_with_deadline` after `handles::alloc_dbc` returns `Some(id)`
    (both the config-failed and sidecar success paths).
  - The rollback guard(s) free the freshly allocated token on unwind/error in
    `SQLAllocHandle`'s ENV arm and around the `alloc_dbc` result.
- `sdk/src/odbc/mod.rs`: `pub type SQLSETPOSIROW = SQLULEN;`.
- `sdk/src/odbc/ffi/statement.rs`: `SQLSetPos`/`set_pos` signatures take
  `SQLSETPOSIROW`; remove `#[unsafe(no_mangle)]` from `fetch_forward_only`.
- `setup/flex_odbc_setup.def` and `setup/build.rs` as specified in Part 3.
- `sdk/abi-tests/tests/common/mod.rs`: `SetPosFn` row argument becomes
  `usize`; add `pub const SQL_ROW_DELETED: u16 = 1;`.
- `sdk/abi-tests/tests/export_table.rs` / `common/mod.rs`: expose
  `pe_export_names` from `common/mod.rs` (or move the parser there) and share
  it with `setup_exports.rs`; add the release/test-DLL recognition helper
  (path contains `test-dll` or file stem ends with `_test`) and the
  allowed-extra rule (exactly the two known test seams for a test DLL, none for
  a release DLL).
- `setup/src/ffi.rs`: `unsafe fn decode_driver_ansi` / `decode_driver_wide`
  with `# Safety`; `run_ansi`/`run_wide` wrap the calls in `unsafe {}`.
- `test-harness/tests/statement_set_pos.rs`: `set_pos` helper's `row_number`
  becomes `SQLSETPOSIROW`; call sites pass `SQLUSMALLINT` operations/locks
  unchanged.

## Docs updates

- `docs/audits/ffi/agreed-findings.md`: mark G5-3, G5-4, G5-13, G5-14, G5-19, G5-20,
  G5-22, G5-24, G5-25, G5-26, G5-28 and the dialog path of G5-2 as covered by
  `10-ffi-abi-safety`; update the queue mapping so no dialog/ABI finding remains
  listed as open for this task. Record that `SQLSETPOSIROW` is `SQLULEN`
  (`UINT64` on `_WIN64`) and that the phase-9 spec's parenthetical is
  superseded.
- `docs/test-specs/phase-9/sqlsetpos.md`: add a one-line note at line 241 that
  `SQLSETPOSIROW` is `SQLULEN` (`UINT64` on `_WIN64`) and this spec supersedes
  the parenthetical (architect edit if the historical spec is frozen; otherwise
  the coder's docs commit).
- `DEVELOPMENT.md`: update the test counts for `sdk/src/setup_engine/dialog.rs`,
  `sdk/src/odbc/ffi/allocation.rs`, `sdk/abi-tests/tests/setup_exports.rs`
  (3 → 4 tests), and `sdk/abi-tests` totals; mention the new `dialog.rs`
  headless tests.
- `BUILD.md`: add a one-line note that `setup/build.rs` passes
  `setup/flex_odbc_setup.def` to the linker so `flex_odbc_setup.dll` exports
  exactly `ConfigDSN` and `ConfigDSNW`; the build command
  (`cargo build --release -p flex-odbc-setup`) is unchanged.
- No change to `docs/export-surface.md` / `exported-symbols.txt` (no entrypoint
  added or removed; `fetch_forward_only` was never listed).

## Acceptance criteria

1. `cargo test -q -p flex-odbc --lib -- --test-threads=1` passes, including
   every Part 1, Part 2, Part 3 (unit), and Part 4 test named above.
2. `cargo build -q -p flex-odbc --features test-trust-roots --target-dir
   target\test-dll`, `cargo build -q --release -p flex-odbc`, and
   `cargo build -q --release -p flex-odbc-setup` succeed.
3. With `FLEX_ODBC_DLL=target\release\flex_odbc.dll`, `cargo test -q -p
   flex-odbc-abi-tests --test export_table -- --test-threads=1` passes (release
   exports match `exported-symbols.txt` exactly; no `FlexOdbcTest*`, no
   `fetch_forward_only`).
4. With `FLEX_ODBC_DLL=target\test-dll\debug\flex_odbc.dll`, `cargo test -q -p
   flex-odbc-abi-tests -- --test-threads=1` passes, including
   `set_pos_row_number_is_64_bit_and_out_of_range_is_hy107`; the test DLL
   exports `exported-symbols.txt` plus the two known test seams only.
5. `cargo test -q -p flex-odbc-abi-tests --test setup_exports --
   --test-threads=1` passes; `setup_dll_exports_exactly_config_dsn_and_config_dsnw`
   reports exactly two names.
6. `cargo test -q -p flex-odbc-test-harness --test statement_set_pos --
   --test-threads=1` passes with the `SQLSETPOSIROW` helper type.
7. `.\scripts\test.ps1` (or `.\scripts\gate.ps1` once before handoff) passes
   with the `SQL*` and `Config*` export filters removed; the unified golden run
   is unchanged.
8. `cargo fmt --all -- --check` and `cargo clippy --workspace --all-targets --
   -D warnings` pass.
9. Static checks: `fetch_forward_only` has no `#[unsafe(no_mangle)]`;
   `decode_driver_ansi`/`decode_driver_wide` are `unsafe fn` with `# Safety`;
   `setup/flex_odbc_setup.def` lists exactly `ConfigDSN` and `ConfigDSNW`;
   `setup/build.rs` emits `/DEF:` and `rerun-if-changed`; `sdk/src/odbc/mod.rs`
   defines `SQLSETPOSIROW = SQLULEN`.
10. `git diff -- test-data/expected tools/sqlserver-baseline` is empty, and
    `REQUIRED_SCENARIOS`, the golden replay set, and `PENDING_REPLAY` are
    unchanged.

## Conflicts / pending

- No SQL Server capture applies: the behavior is Win32 lifetime, Rust FFI
  panic/rollback, ABI width, PE exports, and class registration; no server
  response expresses these. No baseline scenario or query case is added.
- `docs/test-specs/phase-9/sqlsetpos.md` line 241 says `SQLSETPOSIROW` is
  `SQLUSMALLINT`. The Windows SDK (`sqlext.h`/`sqltypes.h`, recorded in
  `docs/audits/ffi/agreed-findings.md` ledger line 76) and the SQLSetPos reference
  Syntax block say `SQLSETPOSIROW` is `SQLULEN` (`UINT64` on `_WIN64`). This
  spec supersedes the parenthetical; the phase-9 behavior and SQLSTATEs are
  unchanged.
- The tester sandbox cannot read the installed Windows Kits headers; the
  `SQLSETPOSIROW`/`SQLULEN` typedef evidence is the findings ledger plus the
  reference Syntax block. The coder/reviewer verify the typedefs against the
  installed `sqlext.h`/`sqltypes.h`.
- The `.def` link must leave `flex_odbc_setup.dll` with exactly the two named
  exports. If MSVC `link.exe` combines rustc's automatic `/EXPORT` directives
  with `/DEF:` and produces an extra symbol, the coder must adjust the link
  until the PE export table is exactly `ConfigDSN` and `ConfigDSNW`; the
  `setup_exports.rs` test is the acceptance oracle.
- Dialog unit tests never show a window (headless hook), but `CreateWindowExW`
  still requires a window station/desktop; the existing setup ABI tests and
  Windows CI runners provide one. If a runner is a non-interactive service
  session where `CreateWindowExW` fails, that is an environment issue, not a
  behavior deviation.
- The panic-injection tests must not be run against an unguarded `window_proc`
  (an unwind out of `extern "system"` aborts the test binary). The coder lands
  the containment and the `TestPanic` seam together; the RED classification is
  by seam, not by running the panic tests pre-fix.
