---
id: FFI003-dialog-stale-wndproc
kind: issue
state: resolved
status_text: resolved (2026-12-29, task A3, PR #1077)
title: overlapping dialogs can leave the window class registered with a stale `WNDPROC`
date: 2026-12-27
track: ffi
priority: medium
effort: M
rationale: overlapping dialogs can leave the window class registered with a stale `WNDPROC`
evidence: `sdk/src/setup_engine/dialog.rs`
action: Count live users of the class and unregister when the last dialog window of this class is destroyed, retrying on each later close if an earlier unregister failed; or give each `run` its own class name (for example add a counter) so each run owns and removes its own class.
source: docs/ffi/agreed-findings.md
plan: PT-13
updated: 2026-12-31
---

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
- **Status.** open. From the Grok review reconciliation (Grok 2026-12-24 M1);
  re-verified at HEAD `c5795686`.
- PR: #1077
- Resolved (2026-12-29, task A3): each dialog run gets its own window class name (`FlexOdbcSetupDialog_<hex HINSTANCE>_<serial>`) so each run owns and unregisters its own class; overlapping dialogs no longer leave a class registered with a stale `WNDPROC`.
