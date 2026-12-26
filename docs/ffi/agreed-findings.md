# Agreed FFI, ABI, and panic-safety findings

Current state (2026-12-16): this intake adjudicates the third-party Grok pass
`target/grok-reviews/05-ffi-abi-panic-safety-review.md`. It adds this ledger;
the other domain ledgers keep their own Grok intakes. Every accepted finding
was reopened in code at `81f8b949` (the review read `9c9444dd`; the worktree is
at `de3260f6`, and `de3260f6..81f8b949` is test-only #742/#743). No source,
test, spec, baseline, or configuration changed.

- Counts: **12 accepted and tasked**, **5 accepted without a task**, **8
  confirmed sound**, **1 already tracked** (G5-17), **1 by design** (G5-21),
  **2 refuted as proposed** (G5-26's headless variant is folded into the task;
  G5-27 has no action).
- Intake: one new task, `10-ffi-abi-safety` (setup panic containment + ABI
  export surface), plus an extension of the pending `10-transport-runtime`
  (module pin, `Presenter` join, `run_call` firewall). No finding gets its own
  PR when a subsystem task exists; each maps to one reviewable change.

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

### Accepted and tasked

- **G5-3 — 1.3 — medium — `window_proc` has no panic firewall.** Covered by
  `10-ffi-abi-safety`.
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
  `10-ffi-abi-safety`.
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
  `10-ffi-abi-safety`.
  `dialog.rs:973` stores a pointer from `&mut *state`; `window_proc` makes a
  second `&mut` (`:1724`); `finish` (`:2149-2155`) calls `DestroyWindow`
  synchronously (WM_DESTROY at `:1774-1776` writes through the second reference)
  and `submit` (`:1850-1879`) calls `MessageBoxW` while `&mut state` is live.
  Formal aliasing UB. **Correction:** Medium is high; the "optimizer caches
  `state.done`" example is not a miscompile today. Fix with G5-3/G5-4:
  `Box::into_raw` once, `Cell`/`RefCell` for re-entrant fields, `&DialogState`
  handlers, and no borrow across `DestroyWindow`/`MessageBoxW`.
- **G5-14 — 2.7 — low — safe fns dereference app pointers.** Covered by
  `10-ffi-abi-safety`.
  `setup/src/ffi.rs:188,201` `decode_driver_ansi`/`wide` are safe `fn`s taking
  `*const u8`/`*const u16` and calling `from_raw_parts`; their only callers are
  `unsafe fn run_ansi:101`/`run_wide:128`. Mark both `unsafe fn` with a
  `# Safety` section; no live bug.
- **G5-19 — 4.2 — low–medium — `SQLSetPos` row width.** Covered by
  `10-ffi-abi-safety`; `SQLSETPOSIROW` is `SQLULEN` (`UINT64` on `_WIN64`) and
  the phase-9 spec's `SQLUSMALLINT` parenthetical is superseded.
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
  `10-ffi-abi-safety`.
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
  `10-ffi-abi-safety`.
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
  `10-ffi-abi-safety`.
  `dialog.rs:992-994`: `GetMessageW` then `if result <= 0 { break; }` consumes a
  `WM_QUIT` posted to the thread and treats `-1` as a normal exit. Fix:
  `if result == 0 { PostQuitMessage(message.wParam as i32); break; }`; treat `-1`
  as an error/cancel.
- **G5-28 — cross-cutting (05-a) — medium — a caught panic in `SQLAllocHandle`
  leaks the environment.** Covered by `10-ffi-abi-safety`.
  `allocation.rs:35` registers the env, and `:39` `env.establish_sidecar()` can
  build a Tokio runtime, spawn a launcher child, and dial TLS. If that panics,
  `guard_with_handle` returns `SQL_ERROR` and the never-returned env token stays
  in the registry with its channel/runtime/child. The `SQL_HANDLE_DBC` arm
  (`alloc_connect`) has the same shape. Fix: free the token on the panic/error
  path (scope guard or inner catch); test with a panicking establish seam.
- **G5-23 — 4.6 — medium–high — threads outlive the DLL.**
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
  timeout.**
  `ipc/grpc.rs:487-510` registers `in_flight` at `:490` and removes it at `:509`;
  a panic in `shared.record` or a lock leaves the entry and the caller's
  `results.recv()` (`:402`) blocks until the per-request deadline instead of a
  mapped `HY000`/`08S01`. Tokio swallows the panic, so this is latency, not a
  crash. Extend `10-transport-runtime` (catch, always resolve).
### CI suggestions

- **G5-25 — CI#1 — accepted.** Covered by `10-ffi-abi-safety`. Half exists:
  `test.ps1:586-644` checks the driver (`SQL*`) and setup DLL (`Config*`);
  `export_table.rs:172` is the only export check CI runs (`ci.yml:344`). Drop
  the filters and add a setup-DLL PE table test to the abi tests — no new job
  or Action change. Folded into G5-20.
- **G5-26 — CI#2 — refuted as CI.** The headless register/unregister-class
  variant is covered by `10-ffi-abi-safety`. Dialog-twice needs an interactive
  desktop; `windows-latest` is session 0 and `MessageBoxW` blocks. A headless
  register/unregister-class variant is a Rust ABI test, folded into G5-22.
- **G5-27 — CI#3 — refuted.** Miri needs a nightly toolchain (the repo pins
  1.100.1) and cannot execute `windows-sys` paths; a separate nightly job
  conflicts with pinned-toolchain reproducibility.

### Hardening and informational (no task)

- **G5-5 — 1.5 — accepted-partial (low).** `AssertUnwindSafe` (`common.rs:48`)
  and poison-recovering locks (`handles/mod.rs:45`) are real, but every
  protected mutation is a plain field write and the `unreachable!` arms key on
  a constructor-set enum (`result_set.rs:1009-1193`), so no concrete
  broken-handle state is reachable; an optional `poisoned` flag is hardening.
- **G5-6 — 1.6 — accepted (informational).** `common.rs:50-70` and
  `setup/src/ffi.rs:69-79` run recovery after `catch_unwind`; `DiagSink::set`
  (`diag.rs:52-56`) can only fail by aborting on allocation. Structural, not
  reachable; an optional nested `catch_unwind`.
- **G5-11 — 2.4 — accepted (low).** Rust-model UB only for an unaligned app
  pointer: `result_set.rs:1538`; `convert/parameter.rs:554,1090,3161,3295,
  3346`; `ffi/diagnostics.rs:136-293` (`as_mut`);
  `statement.rs:3157-3161,3744-3748`; `strings.rs:502-503`. Verifier B adds
  `statement.rs:2377,2423,3129,3166,3496,3509,3717,3753` and
  `strings.rs:37,99` (a zero-length wide `from_raw_parts` still needs
  alignment). Aligned app buffers make this Low with no live defect; a single
  `read_unaligned`/`write_unaligned` pass is a separate hardening PR, not
  tasked because it overlaps both lanes' `strings.rs`/`statement.rs`/
  `parameter.rs` work.
- **G5-12 — 2.5 — accepted-partial (low, optional).**
  `convert/parameter.rs:1267-1282,1348-1362` scan to NUL up to
  `MAX_PARAMETER_BYTES` regardless of `buffer_length`;
  `statement.rs:1420-1437` takes no length. The reference does not define
  `BufferLength` as the `SQL_NTS` scan cap, and an unterminated buffer with
  `SQL_NTS` already violates the bind contract, so this is not a defect
  against a conforming caller. Optional hardening; no task.
- **G5-15 — 2.8 — informational.** `descriptor.rs:287-315,769-770` store app
  pointers as `usize`; correct on Windows x64, but provenance is lost for
  strict-provenance Miri. No action.

### Recorded elsewhere

- **G5-17 — 3.2 — already tracked.** `registry.rs:203-213` checks the
  children, releases the lock, then removes; `alloc_dbc` resolves then inserts
  (`:110-118`), and `ffi/allocation.rs:101-153` widens the window (recheck at
  `:113-128`, `dissolve` at `:145`, `free` at `:152`). Recorded at
  `docs/deferred.md:5726-5729` and `docs/architecture/agreed-findings.md`
  (Grok 3.4). No task.
- **G5-21 — 4.4 — by design.** `odbc/mod.rs:28` is `u16`; the repo targets
  64-bit Windows (`CLAUDE.md:24-25`) and tracks unixODBC under #4
  (`docs/roadmap.md:556-557`). **Correction:** the review's "unixODBC default
  is 2-byte" contradicts `CLAUDE.md:25` ("32-bit on unixODBC"); moot under the
  Windows-only gate. No action beyond a note when #4 starts.

### Confirmed sound surfaces

- **G5-1 — 1.1 — sound.** 92/92 exports guard-first (`ffi/common.rs:17-70`);
  pre-guard `match` only (`ffi/allocation.rs:20-26`); `panic = "unwind"`
  (`Cargo.toml:57-59`).
- **G5-7 — 1.7 — sound.** `post_close` only `PostMessageW`
  (`platform.rs:1894`); the runtime stays off workers (`grpc.rs:111-115,435-461`).
- **G5-8 — 2.1 — sound.** Null→empty, `SQL_NTS` the only negative, 1 MiB cap
  before `from_raw_parts` (`ffi/strings.rs:20-116`; `setup/src/ffi.rs:140-214`).
- **G5-9 — 2.2 — sound.** Negative `BufferLength` rejected, NUL room, even
  wide buffers, surrogate back-off, `BufferLength = 1` guard
  (`ffi/strings.rs:128-511`; `common.rs:87-180`).
- **G5-10 — 2.3 — sound by contract.** Wrapping math, `write_unaligned`
  indicators, `HY107` before the status array
  (`result_set.rs:1470-1481`; `statement.rs:2621-2633`; `connection.rs:660-688`).
- **G5-16 — 3.1 — sound.** Monotonic tokens never dereferenced, typed lookup,
  `Arc` clone before lock release, `HY010`/`HY017`
  (`handles/registry.rs:39-104,194-238`).
- **G5-18 — 4.1 — sound.** Types match `sqltypes.h`, 64-bit gate, 92
  signatures except `SQLSetPos` (`odbc/mod.rs:27-43`; `lib.rs:19-20`).
- **G5-2 — 1.2 — accepted-partial.** The dialog path is covered by
  `10-ffi-abi-safety`; the remaining count is recorded only. ~30 panic sites, not "very few"
  (`connect.rs:167,207`, `result_set.rs:1009-1193`, `launcher.rs:138-858`,
  `setup_engine/engine.rs:389-848`, `provider.rs:402-417`); "all reached from
  guarded exports" is false for the dialog path (G5-3); the poisoning claim is
  correct (`handles/mod.rs:45`, `registry.rs:42-47`, `grpc.rs:579`). The
  dialog part is tasked with G5-3/G5-4; the count is recorded only.

### Queue mapping

| Finding | Task |
|---|---|
| G5-3, G5-4, G5-13, G5-14, G5-19, G5-20, G5-22, G5-24, G5-28 | `10-ffi-abi-safety` — covered |
| G5-2 (dialog path), G5-25, G5-26 (headless class test) | `10-ffi-abi-safety` — covered |
| G5-23, G5-29 | `10-transport-runtime` (extend, lane 1) |
| G5-5, G5-6, G5-11, G5-12, G5-15 | no task — hardening/informational |
| G5-17 | already tracked — `docs/deferred.md:5726-5729` |
| G5-21 | by design — Windows-only |
| G5-27 | refuted — no action |
| G5-1, G5-7, G5-8, G5-9, G5-10, G5-16, G5-18 | sound — no action |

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
   lifetime is the reachable crash.
2. **G5-20 + G5-25 + G5-19** — export surface and `SQLSetPos` width, with the
   ABI tests that make CI catch both.
3. **G5-28 + G5-24 + G5-14** — alloc leak, `WM_QUIT`, `unsafe fn` markers.
4. **G5-23 + G5-29** in `10-transport-runtime` (pin, join, task firewall).
5. The hardening items (G5-5, G5-6, G5-11, G5-12) last, as a separate
   pointer-safety PR when the statement/binding work is quiet.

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
