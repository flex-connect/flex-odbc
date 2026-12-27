# Agreed FFI, ABI, and panic-safety findings

Current state (2026-12-26): recurring `ffi-audit` run against `main` at
`2120401d` (worktree HEAD `21c16b49`; the diff since base is docs/CI/perf-tool
only). Inputs: `docs/ffi/ffi-map.md` (cartographer), `docs/ffi/ffi-review.md`
(evaluator), and the committed ledger below. No source, test, spec, baseline,
or configuration changed.

- Counts: **7 carried open, 12 closed this run, 2 new, 0 disputed**.
- New this run: **A1** (low, `A-PANIC`, dm-proxy exports lack a panic
  firewall), **A2** (low, `A-ABI`, dm-proxy variadic `forward_n` transmute).
- Prior ledger: the 2026-12-16 Grok intake (`G5-1`..`G5-29`) is re-verified
  below; 12 closed, 7 carried open, 7 sound, 1 by design, 2 refuted.

## Recurring FFI audit — 2026-12-26

### Accepted

| ID | Sev | Category | Evidence | one line | owning area |
|---|---|---|---|---|---|
| A1 | low | A-PANIC | code-path | dm-proxy's 57 exports have no `catch_unwind` firewall | `tools/dm-proxy` |
| A2 | low | A-ABI | code-path | dm-proxy forwards every export through a variadic `fn(usize, ...) -> isize` transmute | `tools/dm-proxy` |

### A1 — low — `A-PANIC` — `code-path` — open

- **Evidence.** `tools/dm-proxy/src/lib.rs:162-172` (`fwd!` emits
  `#[unsafe(no_mangle)] pub unsafe extern "system" fn ... -> isize` with no
  `catch_unwind`), `:227-250` (handwritten `SQLGetDiagField`/`SQLGetDiagFieldW`),
  and the 55 `fwd!` exports (`:252-...`). Helpers that can panic: `env_or`
  (`:32-37`), `target_dll`/`log_path` (`:39-46`), `module()` `OnceLock` init
  (`:52-61`), `log_line` (`:69-78`), `forward_n` (`:80-154`).
- **Trigger.** Any panic inside a dm-proxy export body: `format!`/allocation,
  `log_line`, `env_or`, `OnceLock` init, or `forward_n`.
- **Consequence.** The panic unwinds across `extern "system"` into the Driver
  Manager process and aborts it (UB/abort). Dev-only tool, so the blast radius
  is a developer's DM session.
- **Problem.** All 57 dm-proxy exports lack a panic firewall. The host driver's
  96 exports are guarded (G5-1); the setup DLL's two exports are guarded
  (`setup/src/ffi.rs:28-62`); the installer custom actions are guarded
  (`installer/custom-action/src/lib.rs:496-641`). The dm-proxy is the only
  `extern "system"` export surface with no firewall.
- **Smallest proposed fix.** Wrap each `fwd!` body and the two handwritten
  exports in `std::panic::catch_unwind(AssertUnwindSafe(...))`, returning `-1`
  (`SQL_ERROR`) on panic. One file.
- **Scope.** One reviewable PR.
- **Status.** open.

### A2 — low — `A-ABI` — `code-path` — open

- **Evidence.** `tools/dm-proxy/src/lib.rs:80-154` (`forward_n`), `:91`
  (`transmute` to `unsafe extern "system" fn(usize, ...) -> isize`), `:95-152`
  (variadic dispatch by arity 1..13), `:165` (`fwd!` return type `isize`),
  `:158-160` (`ret16` only normalizes logging).
- **Trigger.** Every forwarded call.
- **Consequence.** Calling a non-variadic ODBC export through a variadic
  function pointer with mismatched argument types and return width is UB under
  the Rust/C function-pointer model; the `isize` return relies on the x64
  caller reading only `AX`. Works on Windows x64 today; a future compiler or
  ABI change can miscompile the call. Dev-only.
- **Problem.** The proxy forwards every ODBC signature through one variadic
  transmute instead of per-export typed function pointers.
- **Smallest proposed fix.** Replace the variadic `forward_n` with per-export
  typed `extern "system" fn` pointers (or a macro that declares the exact ODBC
  signature and returns `SQLRETURN`), keeping the raw-value logging. One file.
- **Scope.** One reviewable PR.
- **Status.** open.

### Prior findings (re-verified 2026-12-26)

Re-verified against the current tree. No ID renumbered, reused, or dropped.

| ID | Prior status | Current status | Evidence |
|---|---|---|---|
| G5-1 | sound | still sound | 96/96 host exports guard-first (`ffi/common.rs:19-81`; `ffi/trace.rs:85-180`); `panic = "unwind"` unchanged. |
| G5-2 | accepted-partial | still open (informational count) | Dialog path fixed (G5-3/G5-4/G5-13); remaining ~30 panic sites unchanged (`connect.rs`, `result_set.rs`, `launcher.rs`, `setup_engine/engine.rs`, `provider.rs`). |
| G5-3 | accepted+tasked | fixed | `window_proc` wraps `dispatch_message` in `catch_unwind` (`dialog.rs:3222-3224`); #772 (`5c663bb2`). |
| G5-4 | accepted+tasked | fixed | Panic path clears `GWLP_USERDATA` and destroys (`dialog.rs:3234-3237`); `DialogWindowGuard::cleanup` clears before destroy (`:1755-1756`); `clear_user_data_and_destroy` (`:1778-1802`); #772. |
| G5-5 | accepted-partial (low) | still open (hardening) | `AssertUnwindSafe` (`common.rs:20,29,38,57`) and poison-recovering locks (`handles/mod.rs:63-65`) unchanged; no concrete broken-handle state. |
| G5-6 | accepted (informational) | still open (informational) | Recovery after `catch_unwind` at `common.rs:60-77` and `setup/src/ffi.rs:64-76`; `post_installer_error` (`installer.rs:120-131`) has no panic path beyond allocation abort. |
| G5-7 | sound | still sound | `post_close` only `PostMessageW` (`platform/windows.rs:863-870`). |
| G5-8 | sound | still sound | Null→empty, `SQL_NTS` only negative, 1 MiB cap (`ffi/strings.rs:9-116`; `setup/src/ffi.rs:144-230`). |
| G5-9 | sound | still sound | Negative `BufferLength` rejected, NUL room, even wide buffers, surrogate back-off (`ffi/strings.rs:128-511`; `common.rs:195-257`). |
| G5-10 | sound | still sound | Wrapping math, `write_unaligned` indicators, `HY107` before status array (`result_set.rs`, `statement.rs`, `connection.rs`). |
| G5-11 | accepted (low) | still open | Unaligned app-pointer UB: `diagnostics.rs` `.as_mut()` writes (`:305,312,323,333,357,405,460,472,561,568,578,588,612,670,716,727`), direct derefs in `statement/descriptor.rs:775,779,784,791,795,799`, `statement/fetch.rs:2894,3139,3144,3149,3153,3321,3402,3474,3481`, `statement/exec.rs:1629,1712,2807,3034,3039,3045,3051`, `strings.rs`. |
| G5-12 | accepted-partial (low, optional) | still open | `convert/parameter/character.rs:25,46` and `binary.rs:34,54` NUL scan to `MAX_PARAMETER_BYTES` regardless of `buffer_length`; no task. |
| G5-13 | accepted+tasked | fixed | `window_proc` takes `&*state_ptr` (`dialog.rs:3220`); `dispatch_message` takes `&DialogState` (`:3246-3252`); no second `&mut`; #772. |
| G5-14 | accepted+tasked | fixed | `decode_driver_ansi`/`decode_driver_wide` are `unsafe fn` with `# Safety` (`setup/src/ffi.rs:198-230`); #772. |
| G5-15 | informational | still open (informational) | `SQLSetDescRec` stores app pointers as `usize` (`statement/descriptor.rs:888-891`); no deref. |
| G5-16 | sound | still sound | Monotonic tokens never dereferenced; typed lookup; `Arc` clone before lock release (`handles/registry.rs:47-156,292-386`). |
| G5-17 | already tracked | still open | `docs/deferred/archive/2026-12.md:4584-4588` ("Parent teardown is not locally atomic"); `handles/registry.rs:292-386` child-check/remove window unchanged. |
| G5-18 | sound | still sound | 96 signatures match `sqltypes.h`; `SQLSetPos` now `SQLSETPOSIROW` (`statement/fetch.rs:1369-1374`); 64-bit gate unchanged. |
| G5-19 | accepted+tasked | fixed | `SQLSetPos` `row_number: SQLSETPOSIROW` (`statement/fetch.rs:1371`); `set_pos` `SQLSETPOSIROW` (`:554-556`); internal `usize` (`:212,229`); #959 (`71aef748`). |
| G5-20 | accepted+tasked | fixed | `fetch_forward_only` has no `#[unsafe(no_mangle)]` (`statement/fetch.rs:1467`); setup `.def` exports only `ConfigDSN`/`ConfigDSNW` (`setup/flex_odbc_setup.def:1-4`); `setup/Cargo.toml` `default-features = false`; `setup_exports.rs:230-243` asserts exact PE list; `export_table.rs:77-116` asserts exact host PE list; #772. |
| G5-21 | by design | still by design | `SQLWCHAR = u16` (`odbc/mod.rs:28`); Windows-only target. |
| G5-22 | accepted+tasked | fixed | `dialog_module_handle` uses `GetModuleHandleExW(FROM_ADDRESS|UNCHANGED_REFCOUNT)` (`dialog.rs:1638-1648`); per-module class name (`:1623-1627`); `ClassRegistration` unregisters owned class (`:1602-1620`); `register_dialog_class` (`:1663-1695`); #772. |
| G5-23 | accepted+tasked | fixed for named sites; residual async worker owned by memory M8 | Pins: `Presenter` (`platform/windows.rs:774`), `Launcher` (`launcher.rs:720,1245`), `Transport` (`ipc/grpc.rs:185`); `dismiss` joins if finished else detaches but pinned (`windows.rs:823-853`); launcher idle thread pinned (`launcher.rs:720`); grpc dispatch task pinned via Transport. Async worker not pinned/joined: **Owned by memory M8** (`docs/memory/agreed-findings.md:340-366`, queued `memory-m8-async-worker-pin`). |
| G5-24 | accepted+tasked | fixed | `WM_QUIT` re-post (`dialog.rs:2020-2022`); `-1` treated as error (`:2025-2027`); #772. |
| G5-25 | accepted+tasked | fixed | `export_table.rs:77-116` exact PE list; `setup_exports.rs:230-243` exact setup list; CI runs `cargo test -p flex-odbc-abi-tests --test export_table` and full abi tests (`.github/workflows/ci.yml:770,776`); #772. |
| G5-26 | refuted as CI | still refuted; headless variant fixed via G5-22 | No CI job needed; headless class test folded into G5-22 (fixed). |
| G5-27 | refuted | still refuted | Miri needs nightly and cannot execute `windows-sys` paths; pinned toolchain unchanged. |
| G5-28 | accepted+tasked | fixed | `EnvRollback` (`allocation.rs:45-66`, commit `:100`); `DbcRollback` (`connect.rs:683,708`); #772. |
| G5-29 | accepted+tasked | fixed | `CallGuard` (`ipc/grpc.rs:708-724`) removes `in_flight` and records `HY000` on panic; `run_call` installs it at `:735`; #753 (`fdbaccda`). |

### Disputed — human decision required

None. The cartographer accepted both A1 and A2 in the counter-round.

### Withdrawn (low, with evidence)

None.

### Rejected (non-actionable)

Cold-read candidates refuted in code (full list in `docs/ffi/ffi-review.md`):

- `guard_with_handle` pre-guard `gate_and_poll` (`common.rs:50-53`): uses
  `lock_recover`, `Weak::upgrade`, `handles::is_live`; no panic path.
- `traced_handle`/`traced_alloc_env` pre-body work (`trace.rs:92-115,153`):
  no borrow held across the body; `alloc_handle_impl` checks null at
  `allocation.rs:78`.
- `window_proc` pre-catch `GWLP_USERDATA`/`&*state_ptr` (`dialog.rs:3212,3220`):
  non-panicking read, shared reference; G5-3/G5-4/G5-13 fixed.
- `setup/src/ffi.rs` `finish` and installer recovery outside catch: no panic
  path beyond allocation abort (G5-6 informational).
- `post_close` no `catch_unwind` (`platform/windows.rs:863-870`): only
  `PostMessageW` (G5-7 sound).
- `SQLGetDiagRec`/`SQLGetDiagField` buffer and cast candidates
  (`diagnostics.rs:146-727`): ODBC contract fixes the `SQLState` buffer at 6
  bytes; `capacity == 0` returns before `capacity - 1`; casts use
  `try_from(...).unwrap_or(...)`; header fields ignore `RecNumber` by design.
- `SQLSetEnvAttr`/`SQLSetConnectAttr`/`SQLSetStmtAttr` pointer-as-integer
  (`env.rs:48-190`, `connection.rs:1511-1600`, `attributes.rs:528-577`): raw
  value, no deref.
- `SQLDisconnect` teardown, `SQLEndTran`, `SQLNativeSql`, `SQLDriverConnect`,
  `SQLBrowseConnect`, `SQLConnect`, `SQLGetInfoW`, `SQLGetDiagRec`,
  `SQLGetDescField`, `SQLCopyDesc`, `SQLSetDescRec`, `SQLGetCursorName`,
  `SQLSetCursorName`, `SQLCloseCursor`, `SQLSetStmtAttr`, `SQLGetStmtAttr`,
  `SQLPutData`, `SQLParamData`, `SQLExecDirect`/`SQLPrepare` async path,
  `run_async_capable`, `start_worker`, `SQLCompleteAsync`, `SQLAllocHandle`,
  `SQLFreeHandle`, `free_statements`/`free_descriptors`, `handles::free`,
  `handles/ids.rs`, `SQLGetFunctions`, `SQLGetInfo`, `SQLGetTypeInfo`, and the
  statement/connection entrypoints: behavior per the path-scoped rules; no FFI
  soundness defect found.
- `read_persisted_driver_name` key leak (`installer/custom-action/src/lib.rs:440-494`):
  `RegCloseKey` runs on every path; `capacity` capped at `1_048_576`.
- `SQLGetDiagField`/`W` `SQL_DIAG_DYNAMIC_FUNCTION` empty write
  (`diagnostics.rs:405,612`): safe empty write.

### Accepted by design (not findings)

- `SQLWCHAR = u16` (`odbc/mod.rs:28`): Windows-only target (G5-21).
- Async execute output pointers follow the ODBC async contract: the
  application keeps buffers valid until completion (`exec.rs:602-635,695-882,
  968-1153`).
- `SQLGetStmtAttrW` forwarded get uses the ANSI writer (`attributes.rs:949-982`):
  behavior per `.claude/rules/odbc-attributes.md`.
- `SQLGetDiagField` header fields ignore `RecNumber`
  (`diagnostics.rs:279-502`): per `.claude/rules/odbc-diagnostics.md`.
- `SQLGetInfoW` byte-counted (`connection.rs:818-1050`): per
  `.claude/rules/odbc-strings-wide.md`.
- `SQLSetDescRec` stores app pointers as `usize` (`statement/descriptor.rs:888-891`):
  correct on Windows x64; provenance only (G5-15 informational).

### Suggested order

1. **A1** — dm-proxy panic firewall; the only `extern "system"` export surface
   that can abort the DM process on a panic.
2. **A2** — dm-proxy typed forwarding; removes the variadic-call UB in the same
   file, so it can land with or immediately after A1.

Both are dev-only and low; neither blocks the host driver.

## Grok review intake (2026-12-16)

- **Provenance.** `target/grok-reviews/05-ffi-abi-panic-safety-review.md` is a
  third-party Grok pass read 2026-12-16 against `9c9444dd`, reconciled against
  `81f8b949` in `.worktrees/grok-findings` (branch `feat/grok-review-findings`)
  with verifiers `verified/05-a.md` (1.1–1.7, export/thread scan), `05-b.md`
  (2.1–2.8), and `05-c.md` (3.x, 4.x, Top-5, CI).
- **Method.** A finding is ACCEPTED only when a verifier's `file:line` evidence
  was reopened here and the central claim confirmed. Severity is likelihood of
  breaking a client or host process, not the review's ranking. `G5-*` IDs are
  new and reuse no other ledger's IDs.
- **Dedupe.** `docs/deferred.md`, ADR 0020, `docs/odbc-support.md`, the four
  existing Grok intakes, and the pending `10-*` tasks. Nothing in Section 1–2
  is already fixed; only 3.2 is already recorded.
- **Authority.** Windows SDK `sqltypes.h`/`sql.h`/`sqlext.h` for widths, ADR
  0020 §3 for the setup surface, and the SQLSetPos reference
  (https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetpos-function?view=sql-server-ver17).
- **Status (2026-12-26).** Re-verified in the recurring audit above; each
  finding carries its current status inline.

### Accepted and tasked

- **G5-3 — 1.3 — medium — `window_proc` has no panic firewall.** Covered by
  `10-ffi-abi-safety`. **Status (2026-12-26): fixed** — `window_proc` wraps
  `dispatch_message` in `catch_unwind` (`dialog.rs:3222-3224`); #772.
  `dialog.rs:1709` is an `unsafe extern "system" fn` with no `catch_unwind`;
  `WM_COMMAND` reaches `handle_command` → `submit`/`test_connection`/`enumerate`
  (`:1785-1890`), and `init_ui`/`sync_all`/`rebuild_fields`/`relayout` are
  unguarded (`:978`). An unwind out of a non-unwind ABI aborts the host, so the
  outer guard cannot help. **Correction:** High → Medium; the named Test/List
  triggers need a contract violation ("Never panics",
  `setup-test-button.md:267`, `schema-enumeration.md:270`) and "runtime within a
  runtime" is unreachable (`ipc/grpc.rs:87-90`, `sidecar.rs:803`). The gap is
  real and reachable (`connect.rs:748`, `config_dsn.rs:90`).
- **G5-4 — 1.4 — medium — dangling `GWLP_USERDATA` on unwind.** Covered by
  `10-ffi-abi-safety`. **Status (2026-12-26): fixed** — panic path clears
  `GWLP_USERDATA` and destroys (`dialog.rs:3234-3237`);
  `DialogWindowGuard::cleanup` clears before destroy (`:1755-1756`);
  `clear_user_data_and_destroy` (`:1778-1802`); #772.
  `dialog.rs:918` boxes the state; `:973` publishes `&mut *state` in
  `GWLP_USERDATA`; `init_ui` (`:977`) and the loop (`:985-1047`) run after
  publication; `DestroyWindow` runs only at `:1060-1064`, and the user data is
  never cleared (`:973,1716`). A panic drops the `Box` with the HWND alive, and
  the next message runs `&mut *state_ptr` (`:1724`) on freed memory; `DialogState`
  has no `Drop`, and `init_ui` is a second publication site (05-a).
  **Correction:** High → Medium (no deterministic panic today). Compound: after a
  panic `ConfigDSN`'s `finish` posts an installer error while the window is alive
  (`setup/src/ffi.rs:69-79`) and the setup DLL unloads, leaving the orphan
  `WNDPROC` stale (G5-22).
- **G5-13 — 2.6 — low–medium — second `&mut DialogState`.** Covered by
  `10-ffi-abi-safety`. **Status (2026-12-26): fixed** — `window_proc` takes
  `&*state_ptr` (`dialog.rs:3220`); `dispatch_message` takes `&DialogState`
  (`:3246-3252`); no second `&mut`; #772.
  `dialog.rs:973` stores a pointer from `&mut *state`; `window_proc` makes a
  second `&mut` (`:1724`); `finish` (`:2149-2155`) calls `DestroyWindow`
  synchronously (WM_DESTROY at `:1774-1776` writes through the second reference)
  and `submit` (`:1850-1879`) calls `MessageBoxW` while `&mut state` is live.
  Formal aliasing UB. **Correction:** Medium is high; the "optimizer caches
  `state.done`" example is not a miscompile today. Fix with G5-3/G5-4:
  `Box::into_raw` once, `Cell`/`RefCell` for re-entrant fields, `&DialogState`
  handlers, and no borrow across `DestroyWindow`/`MessageBoxW`.
- **G5-14 — 2.7 — low — safe fns dereference app pointers.** Covered by
  `10-ffi-abi-safety`. **Status (2026-12-26): fixed** — `decode_driver_ansi`/
  `decode_driver_wide` are `unsafe fn` with `# Safety` (`setup/src/ffi.rs:198-230`);
  #772.
  `setup/src/ffi.rs:188,201` `decode_driver_ansi`/`wide` are safe `fn`s taking
  `*const u8`/`*const u16` and calling `from_raw_parts`; their only callers are
  `unsafe fn run_ansi:101`/`run_wide:128`. Mark both `unsafe fn` with a
  `# Safety` section; no live bug.
- **G5-19 — 4.2 — low–medium — `SQLSetPos` row width.** Covered by
  `10-ffi-abi-safety`; `SQLSETPOSIROW` is `SQLULEN` (`UINT64` on `_WIN64`) and
  the phase-9 spec's `SQLUSMALLINT` parenthetical is superseded.
  **Status (2026-12-26): fixed** — `SQLSetPos` `row_number: SQLSETPOSIROW`
  (`statement/fetch.rs:1371`); `set_pos` `SQLSETPOSIROW` (`:554-556`); internal
  `usize` (`:212,229`); #959 (`71aef748`).
  `statement.rs:2874-2879` and `set_pos:2495-2502` declare
  `row_number: SQLUSMALLINT`; `sqlext.h` uses `SQLSETPOSIROW` = `SQLULEN`
  (`UINT64` on `_WIN64`), so the host reads the low 16 bits. **Correction:** the
  rowset cap is 65 535 (`attributes.rs:150`) and `HY107` is
  `index >= rowset_size` (`statement.rs:2623-2631`), so a conforming app cannot
  hit the truncation; only an already-invalid `RowNumber` (e.g. 70 000) becomes a
  valid wrong row when the rowset is ≥ 4 464. Real ABI defect, not "silent data
  corruption". Fix: `SQLULEN`/`SQLSETPOSIROW` end to end, `usize` internally,
  ABI test expects `HY107`.
- **G5-20 — 4.3 — medium — stray export and the setup DLL surface.** Covered by
  `10-ffi-abi-safety`. **Status (2026-12-26): fixed** — `fetch_forward_only`
  has no `#[unsafe(no_mangle)]` (`statement/fetch.rs:1467`); setup `.def`
  exports only `ConfigDSN`/`ConfigDSNW` (`setup/flex_odbc_setup.def:1-4`);
  `setup/Cargo.toml` `default-features = false`; `setup_exports.rs:230-243`
  asserts the exact PE list; `export_table.rs:77-116` asserts the exact host PE
  list; #772.
  `statement.rs:2887` puts `#[unsafe(no_mangle)]` on the private Rust-ABI
  `fetch_forward_only` (`:2891`, `FetchContract` is not `repr(C)`); `dumpbin`
  shows it as ordinal 93, and both gates filter it out (`test.ps1:599`,
  `export_table.rs:172`). **Bigger, missed by the review:**
  `flex_odbc_setup.dll` exports all 92 `SQL*` plus `fetch_forward_only` (95
  symbols), because `setup/Cargo.toml` links `flex-odbc` as an rlib. ADR 0020:52
  and `setup/src/lib.rs:3` require exactly `ConfigDSN`/`ConfigDSNW`;
  `test.ps1:633` filters to `Config*`, and `setup_exports.rs:128-160` only checks
  that those two resolve. CI runs `export_table`/abi tests (`ci.yml:344,346-350`),
  never `test.ps1`, so the setup table is unchecked in CI.
- **G5-22 — 4.5 — high — window class under the EXE `HINSTANCE`.** Covered by
  `10-ffi-abi-safety`. **Status (2026-12-26): fixed** — `dialog_module_handle`
  uses `GetModuleHandleExW(FROM_ADDRESS|UNCHANGED_REFCOUNT)` (`dialog.rs:1638-1648`);
  per-module class name (`:1623-1627`); `ClassRegistration` unregisters the
  owned class (`:1602-1620`); `register_dialog_class` (`:1663-1695`); #772.
  `dialog.rs:1133-1157` registers `"FlexOdbcSetupDialog"` under
  `GetModuleHandleW(null)` (the host EXE) with a DLL `WNDPROC`, ignores the
  `RegisterClassW` return, and uses a per-module `OnceLock` that resets on
  reload; `CreateWindowExW:950-962` uses the same EXE module; no
  `UnregisterClassW` exists. odbcad32 Configure-twice (or a reload at a
  different base) dispatches to a stale `window_proc`; two DLLs share the name.
  ADR 0005 decision 13 places the adapter but not class lifetime. **Correction:**
  High (Critical defensible). Fix: register per `run` with the DLL's own
  `HINSTANCE` (`GetModuleHandleExW(FROM_ADDRESS|UNCHANGED_REFCOUNT)` on
  `window_proc`), check the atom, pass it to `CreateWindowExW`, and
  `UnregisterClassW` after `DestroyWindow`; use a per-module class name for the
  two-DLL case.
- **G5-24 — 4.7 — low — `WM_QUIT` swallowed.** Covered by
  `10-ffi-abi-safety`. **Status (2026-12-26): fixed** — `WM_QUIT` re-post
  (`dialog.rs:2020-2022`); `-1` treated as error (`:2025-2027`); #772.
  `dialog.rs:992-994`: `GetMessageW` then `if result <= 0 { break; }` consumes a
  `WM_QUIT` posted to the thread and treats `-1` as a normal exit. Fix:
  `if result == 0 { PostQuitMessage(message.wParam as i32); break; }`; treat `-1`
  as an error/cancel.
- **G5-28 — cross-cutting (05-a) — medium — a caught panic in `SQLAllocHandle`
  leaks the environment.** Covered by `10-ffi-abi-safety`. **Status
  (2026-12-26): fixed** — `EnvRollback` (`allocation.rs:45-66`, commit `:100`);
  `DbcRollback` (`connect.rs:683,708`); #772.
  `allocation.rs:35` registers the env, and `:39` `env.establish_sidecar()` can
  build a Tokio runtime, spawn a launcher child, and dial TLS. If that panics,
  `guard_with_handle` returns `SQL_ERROR` and the never-returned env token stays
  in the registry with its channel/runtime/child. The `SQL_HANDLE_DBC` arm
  (`alloc_connect`) has the same shape. Fix: free the token on the panic/error
  path (scope guard or inner catch); test with a panicking establish seam.
- **G5-23 — 4.6 — medium–high — threads outlive the DLL.** **Status
  (2026-12-26): fixed for named sites; residual async worker owned by memory
  M8** — pins: `Presenter` (`platform/windows.rs:774`), `Launcher`
  (`launcher.rs:720,1245`), `Transport` (`ipc/grpc.rs:185`); `dismiss` joins if
  finished else detaches but pinned (`windows.rs:823-853`); launcher idle thread
  pinned (`launcher.rs:720`); grpc dispatch task pinned via Transport. The async
  worker (`odbc/async_exec.rs:107-124`) is detached, not joined, and not
  module-pinned: **Owned by memory M8** (`docs/memory/agreed-findings.md:340-366`,
  queued `memory-m8-async-worker-pin`).
  `launcher.rs:301-313,822-858` (launch-mode idle thread, re-armed after the last
  env), `platform.rs:1835-1861` (`Presenter` thread), and
  `ipc/grpc.rs:459-461` (`shutdown_timeout(100ms)`) run DLL code after the last
  handle is freed; `dismiss` (`platform.rs:1863-1885`) drops the `JoinHandle`
  without joining. No `GET_MODULE_HANDLE_EX_FLAG_PIN`, `DllMain`, or
  `FreeLibraryAndExitThread` exists, so a `FreeLibrary` during the idle grace
  period jumps into unmapped code; the setup Test path is the most concrete
  (`odbc/connect.rs:837-861`). **Correction:** "the installer unloads the setup
  DLL" is not evidenced here (`setup/src/installer.rs:82` only loads
  `odbccp32.dll`); the unload is external DM behavior, and the trigger is
  conditional. Extend `10-transport-runtime` (pin the module, join `Presenter`).
- **G5-29 — cross-cutting (05-a) — low — `run_call` panic degrades to a
  timeout.** **Status (2026-12-26): fixed** — `CallGuard` (`ipc/grpc.rs:708-724`)
  removes `in_flight` and records `HY000` on panic; `run_call` installs it at
  `:735`; #753 (`fdbaccda`).
  `ipc/grpc.rs:487-510` registers `in_flight` at `:490` and removes it at `:509`;
  a panic in `shared.record` or a lock leaves the entry and the caller's
  `results.recv()` (`:402`) blocks until the per-request deadline instead of a
  mapped `HY000`/`08S01`. Tokio swallows the panic, so this is latency, not a
  crash. Extend `10-transport-runtime` (catch, always resolve).
### CI suggestions

- **G5-25 — CI#1 — accepted.** Covered by `10-ffi-abi-safety`. **Status
  (2026-12-26): fixed** — `export_table.rs:77-116` exact PE list;
  `setup_exports.rs:230-243` exact setup list; CI runs
  `cargo test -p flex-odbc-abi-tests --test export_table` and full abi tests
  (`.github/workflows/ci.yml:770,776`); #772. Half exists:
  `test.ps1:586-644` checks the driver (`SQL*`) and setup DLL (`Config*`);
  `export_table.rs:172` is the only export check CI runs (`ci.yml:344`). Drop
  the filters and add a setup-DLL PE table test to the abi tests — no new job
  or Action change. Folded into G5-20.
- **G5-26 — CI#2 — refuted as CI.** The headless register/unregister-class
  variant is covered by `10-ffi-abi-safety`. Dialog-twice needs an interactive
  desktop; `windows-latest` is session 0 and `MessageBoxW` blocks. A headless
  register/unregister-class variant is a Rust ABI test, folded into G5-22.
  **Status (2026-12-26): still refuted; headless variant fixed via G5-22.**
- **G5-27 — CI#3 — refuted.** Miri needs a nightly toolchain (the repo pins
  1.100.1) and cannot execute `windows-sys` paths; a separate nightly job
  conflicts with pinned-toolchain reproducibility. **Status (2026-12-26): still
  refuted.**

### Hardening and informational (no task)

- **G5-5 — 1.5 — accepted-partial (low).** **Status (2026-12-26): still open
  (hardening).** `AssertUnwindSafe` (`common.rs:48`) and poison-recovering locks
  (`handles/mod.rs:45`) are real, but every protected mutation is a plain field
  write and the `unreachable!` arms key on a constructor-set enum
  (`result_set.rs:1009-1193`), so no concrete broken-handle state is reachable;
  an optional `poisoned` flag is hardening.
- **G5-6 — 1.6 — accepted (informational).** **Status (2026-12-26): still open
  (informational).** `common.rs:50-70` and `setup/src/ffi.rs:69-79` run recovery
  after `catch_unwind`; `DiagSink::set` (`diag.rs:52-56`) can only fail by
  aborting on allocation. Structural, not reachable; an optional nested
  `catch_unwind`.
- **G5-11 — 2.4 — accepted (low).** **Status (2026-12-26): still open.** Rust-model
  UB only for an unaligned app pointer: `result_set.rs:1538`;
  `convert/parameter.rs:554,1090,3161,3295,3346`; `ffi/diagnostics.rs:136-293`
  (`as_mut`); `statement.rs:3157-3161,3744-3748`; `strings.rs:502-503`. Verifier
  B adds `statement.rs:2377,2423,3129,3166,3496,3509,3717,3753` and
  `strings.rs:37,99` (a zero-length wide `from_raw_parts` still needs
  alignment). Aligned app buffers make this Low with no live defect; a single
  `read_unaligned`/`write_unaligned` pass is a separate hardening PR, not
  tasked because it overlaps both lanes' `strings.rs`/`statement.rs`/
  `parameter.rs` work. Refreshed sites: `diagnostics.rs:305,312,323,333,357,405,
  460,472,561,568,578,588,612,670,716,727`; `statement/descriptor.rs:775,779,
  784,791,795,799`; `statement/fetch.rs:2894,3139,3144,3149,3153,3321,3402,
  3474,3481`; `statement/exec.rs:1629,1712,2807,3034,3039,3045,3051`.
- **G5-12 — 2.5 — accepted-partial (low, optional).** **Status (2026-12-26):
  still open.** `convert/parameter/character.rs:25,46` and `binary.rs:34,54`
  scan to NUL up to `MAX_PARAMETER_BYTES` regardless of `buffer_length`;
  `statement.rs:1420-1437` takes no length. The reference does not define
  `BufferLength` as the `SQL_NTS` scan cap, and an unterminated buffer with
  `SQL_NTS` already violates the bind contract, so this is not a defect
  against a conforming caller. Optional hardening; no task.
- **G5-15 — 2.8 — informational.** **Status (2026-12-26): still open
  (informational).** `statement/descriptor.rs:888-891` stores app pointers as
  `usize`; correct on Windows x64, but provenance is lost for strict-provenance
  Miri. No action.

### Recorded elsewhere

- **G5-17 — 3.2 — already tracked.** **Status (2026-12-26): still open** —
  `docs/deferred/archive/2026-12.md:4584-4588` ("Parent teardown is not locally
  atomic"); `handles/registry.rs:292-386` child-check/remove window unchanged.
  `registry.rs:203-213` checks the children, releases the lock, then removes;
  `alloc_dbc` resolves then inserts (`:110-118`), and `ffi/allocation.rs:101-153`
  widens the window (recheck at `:113-128`, `dissolve` at `:145`, `free` at
  `:152`). Recorded at `docs/deferred.md:5726-5729` and
  `docs/architecture/agreed-findings.md` (Grok 3.4). No task.
- **G5-21 — 4.4 — by design.** **Status (2026-12-26): still by design.**
  `odbc/mod.rs:28` is `u16`; the repo targets 64-bit Windows (`CLAUDE.md:24-25`)
  and tracks unixODBC under #4 (`docs/roadmap.md:556-557`). **Correction:** the
  review's "unixODBC default is 2-byte" contradicts `CLAUDE.md:25` ("32-bit on
  unixODBC"); moot under the Windows-only gate. No action beyond a note when #4
  starts.

### Confirmed sound surfaces

- **G5-1 — 1.1 — sound.** **Status (2026-12-26): still sound.** 96/96 exports
  guard-first (`ffi/common.rs:19-81`; `ffi/trace.rs:85-180`); pre-guard `match`
  only (`ffi/allocation.rs:20-26`); `panic = "unwind"` (`Cargo.toml:57-59`).
- **G5-7 — 1.7 — sound.** **Status (2026-12-26): still sound.** `post_close`
  only `PostMessageW` (`platform/windows.rs:863-870`); the runtime stays off
  workers (`grpc.rs:111-115,435-461`).
- **G5-8 — 2.1 — sound.** **Status (2026-12-26): still sound.** Null→empty,
  `SQL_NTS` the only negative, 1 MiB cap before `from_raw_parts`
  (`ffi/strings.rs:9-116`; `setup/src/ffi.rs:144-230`).
- **G5-9 — 2.2 — sound.** **Status (2026-12-26): still sound.** Negative
  `BufferLength` rejected, NUL room, even wide buffers, surrogate back-off,
  `BufferLength = 1` guard (`ffi/strings.rs:128-511`; `common.rs:195-257`).
- **G5-10 — 2.3 — sound by contract.** **Status (2026-12-26): still sound.**
  Wrapping math, `write_unaligned` indicators, `HY107` before the status array
  (`result_set.rs:1470-1481`; `statement.rs:2621-2633`; `connection.rs:660-688`).
- **G5-16 — 3.1 — sound.** **Status (2026-12-26): still sound.** Monotonic
  tokens never dereferenced, typed lookup, `Arc` clone before lock release,
  `HY010`/`HY017` (`handles/registry.rs:47-156,292-386`).
- **G5-18 — 4.1 — sound.** **Status (2026-12-26): still sound.** Types match
  `sqltypes.h`, 64-bit gate, 96 signatures except `SQLSetPos` (`odbc/mod.rs:27-43`;
  `lib.rs:19-20`).
- **G5-2 — 1.2 — accepted-partial.** **Status (2026-12-26): still open
  (informational count).** The dialog path is covered by `10-ffi-abi-safety`
  and fixed (G5-3/G5-4/G5-13); the remaining count is recorded only. ~30 panic
  sites, not "very few" (`connect.rs:167,207`, `result_set.rs:1009-1193`,
  `launcher.rs:138-858`, `setup_engine/engine.rs:389-848`, `provider.rs:402-417`);
  "all reached from guarded exports" is false for the dialog path (G5-3); the
  poisoning claim is correct (`handles/mod.rs:45`, `registry.rs:42-47`,
  `grpc.rs:579`). The dialog part is tasked with G5-3/G5-4; the count is
  recorded only.

### Queue mapping

| Finding | Task |
|---|---|
| G5-3, G5-4, G5-13, G5-14, G5-19, G5-20, G5-22, G5-24, G5-28 | `10-ffi-abi-safety` — covered, fixed |
| G5-2 (dialog path), G5-25, G5-26 (headless class test) | `10-ffi-abi-safety` — covered, fixed |
| G5-23, G5-29 | `10-transport-runtime` (extend, lane 1) — fixed; G5-23 residual owned by memory M8 |
| G5-5, G5-6, G5-11, G5-12, G5-15 | no task — hardening/informational |
| G5-17 | already tracked — `docs/deferred/archive/2026-12.md:4584-4588` |
| G5-21 | by design — Windows-only |
| G5-27 | refuted — no action |
| G5-1, G5-7, G5-8, G5-9, G5-10, G5-16, G5-18 | sound — no action |
| A1, A2 | no task — dev-only `tools/dm-proxy`; one reviewable PR each |

- `10-ffi-abi-safety`: branch `feat/ffi-abi-safety`, spec
  `docs/test-specs/phase-10/ffi-abi-safety.md`; touches `dialog.rs`,
  `ffi/allocation.rs`, `ffi/statement.rs`, `odbc/mod.rs`, `setup/src/ffi.rs`,
  the setup `.def`/build script, both abi-test gates, and `scripts/test.ps1`.
  Its findings are covered; no dialog/ABI finding remains open.
  `SQLSETPOSIROW` is `SQLULEN` (`UINT64` on `_WIN64`); the phase-9 spec's
  `SQLUSMALLINT` parenthetical is superseded.
- `10-transport-runtime` extension: touches add `sdk/src/launcher.rs`,
  `sdk/src/platform.rs`, and `sdk/src/odbc/connect.rs`.

### Suggested order

1. **G5-22 + G5-3 + G5-4 + G5-13** — one `dialog.rs` change; the class
   lifetime is the reachable crash. **Fixed (#772).**
2. **G5-20 + G5-25 + G5-19** — export surface and `SQLSetPos` width, with the
   ABI tests that make CI catch both. **Fixed (#772, #959).**
3. **G5-28 + G5-24 + G5-14** — alloc leak, `WM_QUIT`, `unsafe fn` markers.
   **Fixed (#772).**
4. **G5-23 + G5-29** in `10-transport-runtime` (pin, join, task firewall).
   **Fixed (#753, #785); G5-23 residual owned by memory M8.**
5. The hardening items (G5-5, G5-6, G5-11, G5-12) last, as a separate
   pointer-safety PR when the statement/binding work is quiet. **Still open.**

## Recurring FFI audit

This ledger is now the cumulative deliverable of the `ffi-audit` skill
(`.claude/skills/ffi-audit/SKILL.md`). The 2026-12-16 Grok intake above uses
`G5-*` IDs; the recurring audit uses `A` IDs and never reuses a `G5` ID. It
covers panic containment at every export and callback, raw pointer and slice
validation, handle validity and use-after-free, ABI widths, calling
conventions and the export table, and module-pin, thread-join, class-
registration, and DLL-unload edges.

Run it with `.\scripts\audit.ps1 -Kind ffi` or `/ffi-audit`. The guard is
`.\scripts\check-audit-deliverable.ps1 -Deliverable docs/ffi/agreed-findings.md -Prefix A -BaselineRef HEAD`.
A repeated or scheduled run must merge, not replace: re-verify every prior
`G5-*` and `A` finding, mark it `fixed` only with evidence, and never renumber,
reuse, or delete an ID.
