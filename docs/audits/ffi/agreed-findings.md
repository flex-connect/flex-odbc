# Agreed FFI, ABI, and panic-safety findings

Current state (2026-12-27): recurring `ffi-audit` run against `main` at
`2120401d` (worktree HEAD `c5795686`; the diff since base is docs/CI/perf-tool
only). Inputs: `docs/ffi/ffi-map.md` (cartographer), `docs/ffi/ffi-review.md`
(evaluator), and the committed ledger below. No source, test, spec, baseline,
or configuration changed. The 2026-12-27 Grok review reconciliation
(`.local/grok-reviews/05-ffi-abi-panic-safety-review.md`, Pass 5 re-run at
`8bda09a2`) added **5 findings: FFI003–FFI004 (Medium), FFI005–FFI007 (Low)**; see the
reconciliation section at the end.

- Counts: **7 carried open, 12 closed this run, 2 new, 0 disputed; 5
  Grok-reconciliation findings (FFI003–FFI007: FFI003/FFI004/FFI005/FFI006/FFI007 fixed, 0 open).**
- New this run: **FFI001** (low, `A-PANIC`, dm-proxy exports lack a panic
  firewall), **FFI002** (low, `A-ABI`, dm-proxy variadic `forward_n` transmute).
- Prior ledger: the 2026-12-16 Grok intake (`FFI008`–`FFI013`, `FFI018`–`FFI039`, `CON011`) is re-verified
  below; 12 closed, 7 carried open, 7 sound, 1 by design, 2 refuted.

## Recurring FFI audit — 2026-12-26

### Accepted

| ID | Sev | Category | Evidence | one line | owning area |
|---|---|---|---|---|---|
| FFI001 | low | A-PANIC | code-path | dm-proxy's 57 exports have no `catch_unwind` firewall | `tools/dm-proxy` |
| FFI002 | low | A-ABI | code-path | dm-proxy forwards every export through a variadic `fn(usize, ...) -> isize` transmute | `tools/dm-proxy` |
| FFI003 | medium | A-LIFE | code-path | overlapping dialogs can leave the window class registered with a stale `WNDPROC` | `sdk/src/setup_engine/dialog.rs` |
| FFI004 | medium | A-LIFE | code-path | setup provider pipe threads detach without a module pin when the job object is unavailable | `sdk/src/setup_engine/provider.rs` |
| FFI005 | low | A-LIFE | code-path | failed `UnregisterClassW` result is ignored | `sdk/src/setup_engine/dialog.rs` |
| FFI006 | low | A-LIFE | code-path | `dialog_module_handle` ignores `GetModuleHandleExW` failure | `sdk/src/setup_engine/dialog.rs` |
| FFI007 | low | A-PTR | code-path | parameter array offsets use plain `+` (debug panic vs release wrap) | `sdk/src/odbc/convert/parameter/array.rs` |

### FFI001 — low — `A-PANIC` — `code-path` — fixed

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
  96 exports are guarded (FFI018); the setup DLL's two exports are guarded
  (`setup/src/ffi.rs:28-62`); the installer custom actions are guarded
  (`installer/custom-action/src/lib.rs:496-641`). The dm-proxy is the only
  `extern "system"` export surface with no firewall.
- **Smallest proposed fix.** Wrap each `fwd!` body and the two handwritten
  exports in `std::panic::catch_unwind(AssertUnwindSafe(...))`, returning `-1`
  (`SQL_ERROR`) on panic. One file.
- **Scope.** One reviewable PR.
- **Status.** fixed (2026-12-28, task `refactor-a1-a2-dm-proxy-firewall`).

### FFI002 — low — `A-ABI` — `code-path` — fixed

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
- **Status.** fixed (2026-12-28, task `refactor-a1-a2-dm-proxy-firewall`).
- **Grok cross-reference (2026-12-27).** Grok 2026-12-24 Minor 10 (matched;
  dev-only DM proxy variadic forwarding).

### Prior findings (re-verified 2026-12-26)

Re-verified against the current tree. No ID renumbered, reused, or dropped.

| ID | Prior status | Current status | Evidence |
|---|---|---|---|
| FFI018 | sound | still sound | 96/96 host exports guard-first (`ffi/common.rs:73-256`; `ffi/trace.rs:85-180`); `panic = "unwind"` unchanged. |
| FFI008 | accepted-partial | still open (informational count) | Dialog path fixed (FFI019/FFI020/FFI025); remaining ~30 panic sites unchanged (`connect.rs`, `result_set.rs`, `launcher.rs`, `setup_engine/engine.rs`, `provider.rs`). |
| FFI019 | accepted+tasked | fixed | `window_proc` wraps `dispatch_message` in `catch_unwind` (`dialog.rs:3222-3224`); #772 (`5c663bb2`). |
| FFI020 | accepted+tasked | fixed | Panic path clears `GWLP_USERDATA` and destroys (`dialog.rs:3234-3237`); `DialogWindowGuard::cleanup` clears before destroy (`:1755-1756`); `clear_user_data_and_destroy` (`:1778-1802`); #772. |
| FFI009 | accepted-partial (low) | fixed | Per-handle poison flag on ENV/DBC/STMT/DESC (statement poisons its implicit descriptors); poisoned-lock recovery is reported to the panic firewall, which poisons the handle and rejects later calls with `HY000`; `SQLFreeHandle`, `SQLFreeStmt(SQL_DROP)`, `SQLDisconnect`, and the diagnostic reads stay available; `AssertUnwindSafe` removed from `common.rs`; fixed 2026-12-31, task `FFI009`. |
| FFI010 | accepted (informational) | still open (informational) | Recovery after `catch_unwind` at `common.rs:75-86` and `setup/src/ffi.rs:64-76`; `post_installer_error` (`installer.rs:120-131`) has no panic path beyond allocation abort. |
| FFI021 | sound | still sound | `post_close` only `PostMessageW` (`platform/windows.rs:863-870`). |
| FFI022 | sound | still sound | Null→empty, `SQL_NTS` only negative, 1 MiB cap (`ffi/strings.rs:9-116`; `setup/src/ffi.rs:144-230`). |
| FFI023 | sound | still sound | Negative `BufferLength` rejected, NUL room, even wide buffers, surrogate back-off (`ffi/strings.rs:128-511`; `common.rs:374-436`). |
| FFI024 | sound | still sound | Wrapping math, `write_unaligned` indicators, `HY107` before status array (`result_set.rs`, `statement.rs`, `connection.rs`). |
| FFI011 | accepted (low) | fixed | App-pointer reads/writes use `write_unaligned`/`read_unaligned` (or byte copies into an aligned `Vec`) in diagnostics, descriptor, fetch, exec, strings, complete_async, result_set (`bind_offset` included), `convert/parameter`, bulk indicators, `SQLAllocHandle`/`traced_alloc_env` output handles, attribute string-length, SQLGetInfo numeric length, SQLNativeSqlW, SQLGetCursorName(W), SQLNumParams, and fetch rows-fetched/row-status; unit tests pass offset-1 pointers; fixed 2026-12-31, task `FFI011`, #1174. |
| FFI012 | accepted-partial (low, optional) | fixed | `SQL_NTS` scan in `character_bytes`/`binary_bytes` capped at `min(buffer_length, MAX_PARAMETER_BYTES)` when `buffer_length > 0`, `HY090` within a bound with no terminator; fixed 2026-12-28, task `refactor-g5-12-nts-scan-cap`. |
| FFI025 | accepted+tasked | fixed | `window_proc` takes `&*state_ptr` (`dialog.rs:3220`); `dispatch_message` takes `&DialogState` (`:3246-3252`); no second `&mut`; #772. |
| FFI026 | accepted+tasked | fixed | `decode_driver_ansi`/`decode_driver_wide` are `unsafe fn` with `# Safety` (`setup/src/ffi.rs:198-230`); #772. |
| FFI013 | informational | still open (informational) | `SQLSetDescRec` stores app pointers as `usize` (`statement/descriptor.rs:888-891`); no deref. |
| FFI027 | sound | still sound | Monotonic tokens never dereferenced; typed lookup; `Arc` clone before lock release (`handles/registry.rs:47-156,292-386`). |
| CON011 | already tracked (medium) | fixed | Parent-child links moved into the registry under the handle-table lock: parent teardown checks children and removes the parent in one critical section, child allocation checks parent liveness and inserts the child plus parent link in one critical section; object child sets and diagnostics updated after the registry lock; the FFI window is closed (`free_handle_impl` calls `handles::free` first and releases/dissolves only on `SQL_SUCCESS`) and `SQLDisconnect` teardown is atomic (closed DBC set under the registry write lock rejects child alloc until reopened); fixed 2026-12-29, task `CON011`. |
| FFI028 | sound | still sound | 96 signatures match `sqltypes.h`; `SQLSetPos` now `SQLSETPOSIROW` (`statement/fetch.rs:1369-1374`); 64-bit gate unchanged. |
| FFI029 | accepted+tasked | fixed | `SQLSetPos` `row_number: SQLSETPOSIROW` (`statement/fetch.rs:1371`); `set_pos` `SQLSETPOSIROW` (`:554-556`); internal `usize` (`:212,229`); #959 (`71aef748`). |
| FFI030 | accepted+tasked | fixed | `fetch_forward_only` has no `#[unsafe(no_mangle)]` (`statement/fetch.rs:1467`); setup `.def` exports only `ConfigDSN`/`ConfigDSNW` (`setup/flex_odbc_setup.def:1-4`); `setup/Cargo.toml` `default-features = false`; `setup_exports.rs:230-243` asserts exact PE list; `export_table.rs:77-116` asserts exact host PE list; #772. |
| FFI031 | by design | still by design | `SQLWCHAR = u16` (`odbc/mod.rs:28`); Windows-only target. |
| FFI032 | accepted+tasked | fixed | `dialog_module_handle` uses `GetModuleHandleExW(FROM_ADDRESS|UNCHANGED_REFCOUNT)` (`dialog.rs:1638-1648`); per-module class name (`:1623-1627`); `ClassRegistration` unregisters owned class (`:1602-1620`); `register_dialog_class` (`:1663-1695`); #772. |
| FFI033 | accepted+tasked | fixed for named sites; residual async worker owned by memory MEM008 | Pins: `Presenter` (`platform/windows.rs:774`), `Launcher` (`launcher.rs:720,1245`), `Transport` (`ipc/grpc.rs:185`); `dismiss` joins if finished else detaches but pinned (`windows.rs:823-853`); launcher idle thread pinned (`launcher.rs:720`); grpc dispatch task pinned via Transport. Async worker not pinned/joined: **Owned by memory MEM008** (`docs/memory/agreed-findings.md:340-366`, queued `memory-m8-async-worker-pin`). |
| FFI034 | accepted+tasked | fixed | `WM_QUIT` re-post (`dialog.rs:2020-2022`); `-1` treated as error (`:2025-2027`); #772. |
| FFI035 | accepted+tasked | fixed | `export_table.rs:77-116` exact PE list; `setup_exports.rs:230-243` exact setup list; CI runs `cargo test -p flex-odbc-abi-tests --test export_table` and full abi tests (`.github/workflows/ci.yml:770,776`); #772. |
| FFI036 | refuted as CI | still refuted; headless variant fixed via FFI032 | No CI job needed; headless class test folded into FFI032 (fixed). |
| FFI037 | refuted | still refuted | Miri needs nightly and cannot execute `windows-sys` paths; pinned toolchain unchanged. |
| FFI038 | accepted+tasked | fixed | `EnvRollback` (`allocation.rs:45-66`, commit `:100`); `DbcRollback` (`connect.rs:683,708`); #772. |
| FFI039 | accepted+tasked | fixed | `CallGuard` (`ipc/grpc.rs:708-724`) removes `in_flight` and records `HY000` on panic; `run_call` installs it at `:735`; #753 (`fdbaccda`). |

### Disputed — human decision required

None. The cartographer accepted both FFI001 and FFI002 in the counter-round.

### Withdrawn (low, with evidence)

None.

### Rejected (non-actionable)

Cold-read candidates refuted in code (full list in `docs/ffi/ffi-review.md`):

- `guard_with_handle` pre-guard `gate_and_poll` (`common.rs:132-134`): uses
  `lock_recover`, `Weak::upgrade`, `handles::is_live`; no panic path.
- `traced_handle`/`traced_alloc_env` pre-body work (`trace.rs:92-115,153`):
  no borrow held across the body; `alloc_handle_impl` checks null at
  `allocation.rs:78`.
- `window_proc` pre-catch `GWLP_USERDATA`/`&*state_ptr` (`dialog.rs:3212,3220`):
  non-panicking read, shared reference; FFI019/FFI020/FFI025 fixed.
- `setup/src/ffi.rs` `finish` and installer recovery outside catch: no panic
  path beyond allocation abort (FFI010 informational).
- `post_close` no `catch_unwind` (`platform/windows.rs:863-870`): only
  `PostMessageW` (FFI021 sound).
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

- `SQLWCHAR = u16` (`odbc/mod.rs:28`): Windows-only target (FFI031).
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
  correct on Windows x64; provenance only (FFI013 informational).

### Suggested order

1. **FFI001** — dm-proxy panic firewall; the only `extern "system"` export surface
   that can abort the DM process on a panic.
2. **FFI002** — dm-proxy typed forwarding; removes the variadic-call UB in the same
   file, so it can land with or immediately after FFI001.

Both are dev-only and low; neither blocks the host driver.

## Grok review intake (2026-12-16)

- **Provenance.** `target/grok-reviews/05-ffi-abi-panic-safety-review.md` is a
  third-party Grok pass read 2026-12-16 against `9c9444dd`, reconciled against
  `81f8b949` in `.worktrees/grok-findings` (branch `feat/grok-review-findings`)
  with verifiers `verified/05-a.md` (1.1–1.7, export/thread scan), `05-b.md`
  (2.1–2.8), and `05-c.md` (3.x, 4.x, Top-5, CI).
- **Method.** A finding is ACCEPTED only when a verifier's `file:line` evidence
  was reopened here and the central claim confirmed. Severity is likelihood of
  breaking a client or host process, not the review's ranking. `FFI008`–`FFI013`, `FFI018`–`FFI039`, and `CON011` IDs are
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

- **FFI019 — 1.3 — medium — `window_proc` has no panic firewall.** Covered by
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
- **FFI020 — 1.4 — medium — dangling `GWLP_USERDATA` on unwind.** Covered by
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
  `WNDPROC` stale (FFI032).
- **FFI025 — 2.6 — low–medium — second `&mut DialogState`.** Covered by
  `10-ffi-abi-safety`. **Status (2026-12-26): fixed** — `window_proc` takes
  `&*state_ptr` (`dialog.rs:3220`); `dispatch_message` takes `&DialogState`
  (`:3246-3252`); no second `&mut`; #772.
  `dialog.rs:973` stores a pointer from `&mut *state`; `window_proc` makes a
  second `&mut` (`:1724`); `finish` (`:2149-2155`) calls `DestroyWindow`
  synchronously (WM_DESTROY at `:1774-1776` writes through the second reference)
  and `submit` (`:1850-1879`) calls `MessageBoxW` while `&mut state` is live.
  Formal aliasing UB. **Correction:** Medium is high; the "optimizer caches
  `state.done`" example is not a miscompile today. Fix with FFI019/FFI020:
  `Box::into_raw` once, `Cell`/`RefCell` for re-entrant fields, `&DialogState`
  handlers, and no borrow across `DestroyWindow`/`MessageBoxW`.
- **FFI026 — 2.7 — low — safe fns dereference app pointers.** Covered by
  `10-ffi-abi-safety`. **Status (2026-12-26): fixed** — `decode_driver_ansi`/
  `decode_driver_wide` are `unsafe fn` with `# Safety` (`setup/src/ffi.rs:198-230`);
  #772.
  `setup/src/ffi.rs:188,201` `decode_driver_ansi`/`wide` are safe `fn`s taking
  `*const u8`/`*const u16` and calling `from_raw_parts`; their only callers are
  `unsafe fn run_ansi:101`/`run_wide:128`. Mark both `unsafe fn` with a
  `# Safety` section; no live bug.
- **FFI029 — 4.2 — low–medium — `SQLSetPos` row width.** Covered by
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
- **FFI030 — 4.3 — medium — stray export and the setup DLL surface.** Covered by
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
- **FFI032 — 4.5 — high — window class under the EXE `HINSTANCE`.** Covered by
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
- **Grok cross-reference (2026-12-27).** Grok 2026-12-24 progress table §4.5
  marks fixed with one gap: overlapping dialogs can leave the class registered
  (M1, added as FFI003).
- **FFI034 — 4.7 — low — `WM_QUIT` swallowed.** Covered by
  `10-ffi-abi-safety`. **Status (2026-12-26): fixed** — `WM_QUIT` re-post
  (`dialog.rs:2020-2022`); `-1` treated as error (`:2025-2027`); #772.
  `dialog.rs:992-994`: `GetMessageW` then `if result <= 0 { break; }` consumes a
  `WM_QUIT` posted to the thread and treats `-1` as a normal exit. Fix:
  `if result == 0 { PostQuitMessage(message.wParam as i32); break; }`; treat `-1`
  as an error/cancel.
- **FFI038 — cross-cutting (05-a) — medium — a caught panic in `SQLAllocHandle`
  leaks the environment.** Covered by `10-ffi-abi-safety`. **Status
  (2026-12-26): fixed** — `EnvRollback` (`allocation.rs:45-66`, commit `:100`);
  `DbcRollback` (`connect.rs:683,708`); #772.
  `allocation.rs:35` registers the env, and `:39` `env.establish_sidecar()` can
  build a Tokio runtime, spawn a launcher child, and dial TLS. If that panics,
  `guard_with_handle` returns `SQL_ERROR` and the never-returned env token stays
  in the registry with its channel/runtime/child. The `SQL_HANDLE_DBC` arm
  (`alloc_connect`) has the same shape. Fix: free the token on the panic/error
  path (scope guard or inner catch); test with a panicking establish seam.
- **FFI033 — 4.6 — medium–high — threads outlive the DLL.** **Status
  (2026-12-26): fixed for named sites; residual async worker owned by memory
  MEM008** — pins: `Presenter` (`platform/windows.rs:774`), `Launcher`
  (`launcher.rs:720,1245`), `Transport` (`ipc/grpc.rs:185`); `dismiss` joins if
  finished else detaches but pinned (`windows.rs:823-853`); launcher idle thread
  pinned (`launcher.rs:720`); grpc dispatch task pinned via Transport. The async
  worker (`odbc/async_exec.rs:107-124`) is detached, not joined, and not
  module-pinned: **Owned by memory MEM008** (`docs/memory/agreed-findings.md:340-366`,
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
- **Grok cross-reference (2026-12-27).** Grok 2026-12-24 progress table §4.6
  marks mostly fixed; one new gap: setup provider detach path (M2, added as
  FFI004). Grok considers the async worker covered by the transport pin; this
  ledger keeps the residual owned by memory MEM008 (see Disputes).
- **FFI039 — cross-cutting (05-a) — low — `run_call` panic degrades to a
  timeout.** **Status (2026-12-26): fixed** — `CallGuard` (`ipc/grpc.rs:708-724`)
  removes `in_flight` and records `HY000` on panic; `run_call` installs it at
  `:735`; #753 (`fdbaccda`).
  `ipc/grpc.rs:487-510` registers `in_flight` at `:490` and removes it at `:509`;
  a panic in `shared.record` or a lock leaves the entry and the caller's
  `results.recv()` (`:402`) blocks until the per-request deadline instead of a
  mapped `HY000`/`08S01`. Tokio swallows the panic, so this is latency, not a
  crash. Extend `10-transport-runtime` (catch, always resolve).
### CI suggestions

- **FFI035 — CI#1 — accepted.** Covered by `10-ffi-abi-safety`. **Status
  (2026-12-26): fixed** — `export_table.rs:77-116` exact PE list;
  `setup_exports.rs:230-243` exact setup list; CI runs
  `cargo test -p flex-odbc-abi-tests --test export_table` and full abi tests
  (`.github/workflows/ci.yml:770,776`); #772. Half exists:
  `test.ps1:586-644` checks the driver (`SQL*`) and setup DLL (`Config*`);
  `export_table.rs:172` is the only export check CI runs (`ci.yml:344`). Drop
  the filters and add a setup-DLL PE table test to the abi tests — no new job
  or Action change. Folded into FFI030.
- **FFI036 — CI#2 — refuted as CI.** The headless register/unregister-class
  variant is covered by `10-ffi-abi-safety`. Dialog-twice needs an interactive
  desktop; `windows-latest` is session 0 and `MessageBoxW` blocks. A headless
  register/unregister-class variant is a Rust ABI test, folded into FFI032.
  **Status (2026-12-26): still refuted; headless variant fixed via FFI032.**
- **FFI037 — CI#3 — refuted.** Miri needs a nightly toolchain (the repo pins
  1.100.1) and cannot execute `windows-sys` paths; a separate nightly job
  conflicts with pinned-toolchain reproducibility. **Status (2026-12-26): still
  refuted.**

### Hardening and informational (no task)

- **FFI009 — 1.5 — accepted-partial (low).** **Status (2026-12-31): fixed (task
  `FFI009`).** Each ENV/DBC/STMT/DESC handle carries a poison flag (a statement
  also poisons its four implicit descriptors). `sync.rs` reports a recovered
  lock poison on the current thread, and the FFI panic firewall poisons the
  handle and rejects later calls with `HY000` instead of reusing possibly
  inconsistent state; teardown (`SQLFreeHandle`, `SQLFreeStmt(SQL_DROP)`,
  `SQLDisconnect`) and the diagnostic reads still run on a poisoned handle.
  `AssertUnwindSafe` is removed from `common.rs` (`guard*` require
  `UnwindSafe`); the async worker
  poisons the statement on panic and keeps `AssertUnwindSafe` because its
  generic body is not `UnwindSafe`.
- **Grok cross-reference (2026-12-27).** Grok 2026-12-24 Minor 3 (matched;
  fixed 2026-12-31, task `FFI009`).
- **FFI010 — 1.6 — accepted (informational).** **Status (2026-12-26): still open
  (informational).** `common.rs:75-86` and `setup/src/ffi.rs:69-79` run recovery
  after `catch_unwind`; `DiagSink::set` (`diag.rs:52-56`) can only fail by
  aborting on allocation. Structural, not reachable; an optional nested
  `catch_unwind`.
- **Grok cross-reference (2026-12-27).** Grok 2026-12-24 Minor 4 (matched;
  still open).
- **FFI011 — 2.4 — accepted (low).** **Status (2026-12-31): fixed (task
  `FFI011`, #1174).** App-pointer integer writes and reads go through
  `write_unaligned`/`read_unaligned`; slice copies from application buffers
  use byte `copy_nonoverlapping` into an aligned `Vec` so a zero-length
  `from_raw_parts` is never formed on a possibly unaligned pointer.
  Zero-length copies are skipped because `copy_nonoverlapping` still
  requires alignment. Files:
  `sdk/src/odbc/ffi/diagnostics.rs`, `statement/descriptor.rs`,
  `statement/fetch.rs`, `statement/exec.rs`, `strings.rs`,
  `complete_async.rs`, `sdk/src/odbc/result_set.rs` (including `bind_offset`),
  `sdk/src/odbc/convert/parameter/{mod,character,binary,array}.rs`,
  `sdk/src/odbc/stmt/fetch.rs` rows-fetched and row-status,
  `statement/bulk.rs` indicators, `allocation.rs`/`trace.rs` output handles,
  `common.rs` attribute string-length, `connection.rs` SQLGetInfo length and
  SQLNativeSqlW, and `statement/attributes.rs` SQLGetCursorName(W). Null checks,
  SQLSTATEs, and ODBC behavior are unchanged. Unit tests pass offset-1
  app pointers through SQLGetDiagField header fields, SQLColAttribute/
  SQLDescribeCol/SQLGetDescRec/SQLRowCount numeric outputs, SQLGetData
  length-or-indicator, SQLParamData, SQLCompleteAsync, string length/wide
  NTS reads, parameter conversion, SQLAllocHandle, SQLGetCursorName,
  SQLNumParams, fetch rows-fetched/row-status, a zero-length wide write, and
  `bind_offset`.
- **Grok cross-reference (2026-12-27).** Grok 2026-12-24 Minor 1 (matched;
  fixed; Grok added `ffi/complete_async.rs` and `result_set.rs`, both
  covered).
- **FFI012 — 2.5 — accepted-partial (low, optional).** **Status (2026-12-28):
  fixed (task `refactor-g5-12-nts-scan-cap`).** `convert/parameter/character.rs`
  and `binary.rs` now cap the `SQL_NTS` scan at
  `min(buffer_length, MAX_PARAMETER_BYTES)` when `buffer_length > 0` (a wide
  scan only tests a full two-byte unit within the cap) and return `HY090` with
  the no-NUL-terminator-within-the-bound message when no terminator falls
  within it; with
  `buffer_length <= 0` the 1 MiB cap still applies. The reference does not
  define `BufferLength` as the `SQL_NTS` scan cap, and an unterminated buffer
  with `SQL_NTS` already violates the bind contract, so this is not a defect
  against a conforming caller.
- **Grok cross-reference (2026-12-27).** Grok 2026-12-24 Minor 2 (matched;
  fixed).
- **FFI013 — 2.8 — informational.** **Status (2026-12-26): still open
  (informational).** `statement/descriptor.rs:888-891` stores app pointers as
  `usize`; correct on Windows x64, but provenance is lost for strict-provenance
  Miri. No action.

### Recorded elsewhere

- **CON011 — 3.2 — accepted (medium).** **Status (2026-12-29): fixed (task
  `CON011`).** `handles/registry.rs` now keeps parent-child links in the
  registry under the same `RwLock` as the handle table. `free` checks a
  parent's children and removes the parent under one write lock, and
  `alloc_dbc`/`alloc_stmt`/`alloc_desc` check parent liveness and insert the
  child plus its parent link (including the four implicit statement
  descriptors, linked to the statement) under one write lock. The object child
  sets remain the child views, updated only after the registry lock is
  released, and `HY010` diagnostics are set after release. The FFI window is
  closed: `free_handle_impl` calls `handles::free` first and calls
  `dbc.release()`/`env.dissolve()` only on `SQL_SUCCESS`, so a concurrent
  child allocation cannot tear down the sidecar session after the parent
  stays live. `SQLDisconnect` teardown is atomic too: `free_statements` and
  `free_descriptors` remove the parent's registry children (with their
  descendants) under the registry write lock and set a closed mark on the DBC
  that `alloc_stmt`/`alloc_desc` check until the connection is reopened.
  Previously the child-check/remove window was
  `docs/deferred/archive/2026-12.md:4591-4595` ("Parent teardown is not
  locally atomic"; `:4584-4588` is the Rust sample cancel bullet); tracked at
  `docs/tracking/items/2026-12/CON011.md` and
  `docs/architecture/agreed-findings.md` (Grok 3.4).
- **Grok cross-reference (2026-12-27).** Grok 2026-12-24 Minor 5 (matched;
  fixed).
- **FFI031 — 4.4 — by design.** **Status (2026-12-26): still by design.**
  `odbc/mod.rs:28` is `u16`; the repo targets 64-bit Windows (`CLAUDE.md:24-25`)
  and tracks unixODBC under #4 (`docs/roadmap.md:556-557`). **Correction:** the
  review's "unixODBC default is 2-byte" contradicts `CLAUDE.md:25` ("32-bit on
  unixODBC"); moot under the Windows-only gate. No action beyond a note when #4
  starts.
- **Grok cross-reference (2026-12-27).** Grok 2026-12-24 Minor 6 (matched;
  by design).

### Confirmed sound surfaces

- **FFI018 — 1.1 — sound.** **Status (2026-12-26): still sound.** 96/96 exports
  guard-first (`ffi/common.rs:73-256`; `ffi/trace.rs:85-180`); pre-guard `match`
  only (`ffi/allocation.rs:20-26`); `panic = "unwind"` (`Cargo.toml:57-59`).
- **FFI021 — 1.7 — sound.** **Status (2026-12-26): still sound.** `post_close`
  only `PostMessageW` (`platform/windows.rs:863-870`); the runtime stays off
  workers (`grpc.rs:111-115,435-461`).
- **FFI022 — 2.1 — sound.** **Status (2026-12-26): still sound.** Null→empty,
  `SQL_NTS` the only negative, 1 MiB cap before `from_raw_parts`
  (`ffi/strings.rs:9-116`; `setup/src/ffi.rs:144-230`).
- **FFI023 — 2.2 — sound.** **Status (2026-12-26): still sound.** Negative
  `BufferLength` rejected, NUL room, even wide buffers, surrogate back-off,
  `BufferLength = 1` guard (`ffi/strings.rs:128-511`; `common.rs:374-436`).
- **FFI024 — 2.3 — sound by contract.** **Status (2026-12-26): still sound.**
  Wrapping math, `write_unaligned` indicators, `HY107` before the status array
  (`result_set.rs:1470-1481`; `statement.rs:2621-2633`; `connection.rs:660-688`).
- **FFI027 — 3.1 — sound.** **Status (2026-12-26): still sound.** Monotonic
  tokens never dereferenced, typed lookup, `Arc` clone before lock release,
  `HY010`/`HY017` (`handles/registry.rs:47-156,292-386`).
- **FFI028 — 4.1 — sound.** **Status (2026-12-26): still sound.** Types match
  `sqltypes.h`, 64-bit gate, 96 signatures except `SQLSetPos` (`odbc/mod.rs:27-43`;
  `lib.rs:19-20`).
- **FFI008 — 1.2 — accepted-partial.** **Status (2026-12-26): still open
  (informational count).** The dialog path is covered by `10-ffi-abi-safety`
  and fixed (FFI019/FFI020/FFI025); the remaining count is recorded only. ~30 panic
  sites, not "very few" (`connect.rs:167,207`, `result_set.rs:1009-1193`,
  `launcher.rs:138-858`, `setup_engine/engine.rs:389-848`, `provider.rs:402-417`);
  "all reached from guarded exports" is false for the dialog path (FFI019); the
  poisoning claim is correct (`handles/mod.rs:45`, `registry.rs:42-47`,
  `grpc.rs:579`). The dialog part is tasked with FFI019/FFI020; the count is
  recorded only.

### Queue mapping

| Finding | Task |
|---|---|
| FFI019, FFI020, FFI025, FFI026, FFI029, FFI030, FFI032, FFI034, FFI038 | `10-ffi-abi-safety` — covered, fixed |
| FFI008 (dialog path), FFI035, FFI036 (headless class test) | `10-ffi-abi-safety` — covered, fixed |
| FFI033, FFI039 | `10-transport-runtime` (extend, lane 1) — fixed; FFI033 residual owned by memory MEM008 |
| FFI009 | fixed (2026-12-31, task `FFI009`) — per-handle poison flag; lock-poison recovery reported to the panic firewall |
| FFI010, FFI013 | no task — hardening/informational |
| FFI011 | fixed (2026-12-31, task `FFI011`, #1174) — unaligned app-pointer reads/writes use `write_unaligned`/`read_unaligned` |
| FFI012 | fixed (2026-12-28, task `refactor-g5-12-nts-scan-cap`) — `SQL_NTS` scan capped at `buffer_length` |
| CON011 | fixed (2026-12-29, task `CON011`) — parent teardown and child allocation serialized under the registry lock; FFI window closed and `SQLDisconnect` teardown atomic |
| FFI031 | by design — Windows-only |
| FFI037 | refuted — no action |
| FFI018, FFI021, FFI022, FFI023, FFI024, FFI027, FFI028 | sound — no action |
| FFI001, FFI002 | fixed (2026-12-28, task `refactor-a1-a2-dm-proxy-firewall`) — dev-only `tools/dm-proxy` |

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

1. **FFI032 + FFI019 + FFI020 + FFI025** — one `dialog.rs` change; the class
   lifetime is the reachable crash. **Fixed (#772).**
2. **FFI030 + FFI035 + FFI029** — export surface and `SQLSetPos` width, with the
   ABI tests that make CI catch both. **Fixed (#772, #959).**
3. **FFI038 + FFI034 + FFI026** — alloc leak, `WM_QUIT`, `unsafe fn` markers.
   **Fixed (#772).**
4. **FFI033 + FFI039** in `10-transport-runtime` (pin, join, task firewall).
   **Fixed (#753, #785); FFI033 residual owned by memory MEM008.**
5. The hardening items (FFI009, FFI010, FFI011) last, as a separate
   pointer-safety PR when the statement/binding work is quiet. **FFI009 fixed
   (2026-12-31, task `FFI009`); FFI011 fixed (2026-12-31, task `FFI011`, #1174);
   FFI010 still open; FFI012 fixed
   (2026-12-28, task `refactor-g5-12-nts-scan-cap`).**

## Recurring FFI audit

This ledger is now the cumulative deliverable of the `ffi-audit` skill
(`.claude/skills/ffi-audit/SKILL.md`). The 2026-12-16 Grok intake above uses
`FFI008`–`FFI013`, `FFI018`–`FFI039`, and `CON011` IDs; the recurring audit uses `FFI` IDs and never reuses an intake ID. It
covers panic containment at every export and callback, raw pointer and slice
validation, handle validity and use-after-free, ABI widths, calling
conventions and the export table, and module-pin, thread-join, class-
registration, and DLL-unload edges.

Run it with `.\scripts\audit.ps1 -Kind ffi` or `/ffi-audit`. The guard is
`.\scripts\check-audit-deliverable.ps1 -Deliverable docs/ffi/agreed-findings.md -Prefix FFI -BaselineRef HEAD`.
A repeated or scheduled run must merge, not replace: re-verify every prior
`FFI` finding, mark it `fixed` only with evidence, and never renumber,
reuse, or delete an ID.

## Grok review reconciliation (2026-12-27)

Provenance: `.local/grok-reviews/05-ffi-abi-panic-safety-review.md` (Grok,
Pass 5 re-run, reviewed `main` `8bda09a2`, 2026-12-24). Reconciled 2026-12-27
against this ledger at `c5795686` (code identical to the audit base `2120401d`
except `tools/perf`). The review's 12 findings (2 Medium, 10 Minor) are diffed
by substance, not ID. Every Grok-only finding was re-verified in code at
`c5795686`. No source, test, spec, baseline, or configuration changed in this
reconciliation.

Counts: **7 matched** (Minors 1–6, Minor 10), **5 Grok-only** (M1, M2, Minors
7–9; added as FFI003–FFI007), **1 ours-only finding** (FFI001; plus ledger entries Grok
did not address, listed below).

### Matched findings

| Grok | Grok severity | Deliverable entry | Disposition / note |
|---|---|---|---|
| Minor 1 | Low | FFI011 (fixed, `FFI011`) | Uneven alignment; Grok adds sites including `ffi/complete_async.rs` and `result_set.rs`; both covered. |
| Minor 2 | Low | FFI012 (fixed, `refactor-g5-12-nts-scan-cap`) | `SQL_NTS` parameter scan capped at `BufferLength`. |
| Minor 3 | Low | FFI009 (fixed, `FFI009`) | Poison recovery reuses state after a caught panic; per-handle poison flag, recovered lock poison poisons the handle. |
| Minor 4 | Low | FFI010 (open, informational) | Panic recovery runs outside the firewall. |
| Minor 5 | Low | CON011 (fixed, `CON011`) | Check-then-remove race in `free`; parent teardown and child allocation serialized under the registry lock; FFI window closed and `SQLDisconnect` teardown atomic. |
| Minor 6 | Low | FFI031 (by design) | `SQLWCHAR` is `u16`. |
| Minor 10 | Low | FFI002 (fixed, `refactor-a1-a2-dm-proxy-firewall`) | Dev-only dm-proxy variadic forwarding. |

Grok's progress table also confirms the status of the Dec 16 findings:
FFI019, FFI020, FFI025, FFI026, FFI029, FFI030, FFI034, FFI038, FFI039 fixed; FFI032
fixed with gap M1 (FFI003); FFI033 mostly fixed with gap M2 (FFI004); FFI012 fixed
(2026-12-28, task `refactor-g5-12-nts-scan-cap`); CON011 fixed
(2026-12-29, task `CON011`; FFI window closed and `SQLDisconnect` teardown
atomic); FFI009 fixed (2026-12-31, task `FFI009`; per-handle poison flag and
lock-poison reporting to the panic firewall); FFI011 fixed (2026-12-31, task
`FFI011`, #1174); FFI010, FFI031 still open;
FFI018, FFI022, FFI023, FFI027, FFI028 sound;
FFI024 sound by contract (Grok Minor 9 references the fetch path's `wrapping_*`
math); FFI035 confirmed (both export tests run in CI). Grok does not address
FFI008 (informational panic-site count), FFI021 (`post_close` sound), FFI013
(informational `SQLSetDescRec` pointer provenance), FFI036 (refuted CI dialog
test), or FFI037 (refuted Miri).

### Grok-only findings (added as FFI003–FFI007)

| Grok | New ID | Severity | One line | Status |
|---|---|---|---|---|
| M1 | FFI003 | Medium | Two dialogs of the same DLL open at once can leave the window class registered with a stale `WNDPROC` | fixed |
| M2 | FFI004 | Medium | Setup provider pipe threads detach without a module pin when the job object is unavailable | fixed |
| Minor 7 | FFI005 | Low | Failed `UnregisterClassW` result is ignored (part of M1) | fixed |
| Minor 8 | FFI006 | Low | `dialog_module_handle` ignores `GetModuleHandleExW` failure | fixed |
| Minor 9 | FFI007 | Low | Parameter array offsets use plain `+` (debug panic vs release wrap) | fixed |

### Ours-only findings (missed by Grok)

| Deliverable entry | Ours-only finding |
|---|---|
| FFI001 | dm-proxy's 57 exports have no `catch_unwind` firewall; Grok's review does not mention the dm-proxy export surface. |

### New findings (FFI003–FFI007)

#### FFI003 — M1 — Medium — overlapping dialogs can leave the window class registered

- **Evidence.** `sdk/src/setup_engine/dialog.rs:1602-1620`
  (`ClassRegistration::unregister` unregisters only when `owned` is true),
  `:1663-1695` (`register_dialog_class` returns `owned: false` on
  `ERROR_CLASS_ALREADY_EXISTS`), `:1623-1627` (the class name is
  `FlexOdbcSetupDialog_<hex HINSTANCE>`, shared by every dialog of one DLL),
  `:1759-1763` and `:2069-2075` (cleanup calls `class.unregister()`).
- **Trigger.** Two dialogs of the same DLL open at once (for example two
  `SQL_DRIVER_PROMPT` connects, or a setup dialog and a prompt). The first
  closes first; its `UnregisterClassW` fails because the second window still
  uses the class, and the result is ignored. The second closes with
  `owned: false` and does not unregister.
- **Consequence.** The class stays registered with a `WNDPROC` inside the DLL.
  After a later DLL unload and reload at a new base, the next `RegisterClassW`
  gets `ERROR_CLASS_ALREADY_EXISTS`, and `CreateWindowExW` calls the stale
  `window_proc` (access violation).
- **Problem.** Class lifetime is per-registration, not per-live-window; only
  the run that created the class unregisters it.
- **Smallest proposed fix.** Count live users of the class and unregister when
  the last dialog window of this class is destroyed, retrying on each later
  close if an earlier unregister failed; or give each `run` its own class name
  (for example add a counter) so each run owns and removes its own class.
- **Scope.** One reviewable PR.
- **Status.** fixed (2026-12-29, task `FFI003`). From the Grok review
  reconciliation (Grok 2026-12-24 M1); re-verified at HEAD `c5795686`.

#### FFI004 — M2 — Medium — setup provider pipe threads detach without a module pin

- **Evidence.** `sdk/src/setup_engine/provider.rs:321-327` (writer and reader
  threads run the pipe I/O), `:388-402` (on `TimedOut`, `TooLarge`, or
  `WaitFailed` it calls `stop_provider`), `:459-473` (`stop_provider`: when
  `job` is `None`, it reaps the child and returns, dropping both `JoinHandle`s
  without a join), `:291-307` (`job` is `None` when `Job::create()` or
  `job.assign(&child)` fails), `sdk/src/platform/windows.rs:112-116`
  (`PinSite` has only `Presenter`, `Launcher`, and `Transport`; the provider is
  not a pin site).
- **Trigger.** A setup provider call times out (or gives an oversize reply or
  wait failure) while the job object could not be created or assigned, and the
  setup DLL is then unloaded after `ConfigDSN` returns. All three must happen,
  so this is rare.
- **Consequence.** The detached thread may still be blocked on a surviving
  pipe and runs code from the driver or setup DLL; after the DLL is unloaded,
  the thread returns into unmapped code.
- **Problem.** Provider pipe threads can outlive the DLL without a module pin.
- **Smallest proposed fix.** Call `pin_module` before the provider spawns its
  pipe threads (add a `PinSite::Provider`), or wait a short bound for the
  threads after killing the child and pin only if they are still running.
- **Scope.** One reviewable PR.
- **Status.** fixed (2026-12-29, task `FFI004`). From the Grok review
  reconciliation (Grok 2026-12-24 M2); re-verified at HEAD `c5795686`.

#### FFI005 — Minor 7 — Low — failed `UnregisterClassW` result is ignored

- **Evidence.** `sdk/src/setup_engine/dialog.rs:1611-1618`
  (`UnregisterClassW` result is not checked).
- **Trigger.** `UnregisterClassW` fails, for example because another window
  still uses the class (FFI003).
- **Consequence.** A failed unregister is silent; the class remains registered
  with a stale `WNDPROC` (part of FFI003).
- **Problem.** The return value is ignored.
- **Smallest proposed fix.** Check the `UnregisterClassW` result and
  retry/record the failure; fold into FFI003's class-lifetime fix.
- **Scope.** One reviewable PR (with FFI003).
- **Status.** fixed (2026-12-28, task `refactor-a5-a6-dialog-handle`). From
  the Grok review reconciliation (Grok 2026-12-24 Minor 7); re-verified at
  HEAD `c5795686`.

#### FFI006 — Minor 8 — Low — `dialog_module_handle` ignores `GetModuleHandleExW` failure

- **Evidence.** `sdk/src/setup_engine/dialog.rs:1638-1648` ignores the
  `GetModuleHandleExW` return; `module` stays null on failure.
- **Trigger.** `GetModuleHandleExW` fails (very unlikely).
- **Consequence.** `hinstance` stays null and the class would again be
  registered in the EXE namespace (the old FFI032 Critical case).
- **Problem.** The return value is not checked.
- **Smallest proposed fix.** Check the return; on failure return an error or
  cancel instead of registering under a null module.
- **Scope.** One reviewable PR.
- **Status.** fixed (2026-12-28, task `refactor-a5-a6-dialog-handle`). From
  the Grok review reconciliation (Grok 2026-12-24 Minor 8); re-verified at
  HEAD `c5795686`.

#### FFI007 — Minor 9 — Low — parameter array offsets use plain `+`

- **Evidence.** `sdk/src/odbc/convert/parameter/array.rs:131-135` computes
  `binding.value as isize + row * data_stride + offset` and the indicator
  equivalent with plain `+`/`*`.
- **Trigger.** A huge stride or offset in a parameter array binding.
- **Consequence.** In a debug build the arithmetic panics (caught by the guard,
  so `SQL_ERROR`); in release it wraps like the fetch path's `wrapping_*` math
  (`sdk/src/odbc/result_set.rs:2302-2303`). Behavior differs by build profile.
- **Problem.** Plain arithmetic instead of `wrapping_*`.
- **Smallest proposed fix.** Use `wrapping_add`/`wrapping_mul` for the same
  behavior in both builds.
- **Scope.** One reviewable PR.
- **Status.** fixed (2026-12-28, task `refactor-a7-param-array-wrapping`).
  From the Grok review reconciliation (Grok 2026-12-24 Minor 9); re-verified
  at HEAD `f7bb48dc`.

### Suggested order (Grok reconciliation)

1. **FFI003 + FFI005 + FFI006** — dialog class lifetime and module-handle check; one
   `dialog.rs` change.
2. **FFI004** — provider module pin; one `provider.rs` plus `PinSite` change.
3. **FFI007** — parameter array wrapping math; one `array.rs` change.

### Disputes / uncertainties

- No finding is disputed.
- FFI033 vs Grok: Grok's progress table marks §4.6 mostly fixed and says the
  async worker starts only after a sidecar request and every transport pins
  first, so it considers the worker covered by the transport pin. This ledger
  keeps the residual owned by memory MEM008 (detached, not joined, no direct pin);
  no status change.
- FFI005 is part of FFI003; FFI005 is fixed (retry and record `UnregisterClassW`) and FFI003
  is fixed (per-run window class name with independent unregister).
- FFI006 is fixed; very unlikely to fail (Grok's words); kept Low.
- FFI007: Grok cites `result_set.rs:2273-2274` for the fetch path's wrapping math;
  at `c5795686` the wrapping math is at `result_set.rs:2302-2303`
  (`result_set.rs` changed between `8bda09a2` and `2120401d`). FFI007 is fixed
  (wrapping math in `binding_for_set`).
- M1 and M2 are Medium in Grok's scale; this ledger keeps Medium per the
  skill's definition (stale object after unload; missing guard on a rare path).
