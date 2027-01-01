---
id: FFI001-dm-proxy-catch-unwind
kind: issue
state: resolved
status_text: resolved (2026-12-28, task refactor-a1-a2-dm-proxy-firewall, PR #1024)
title: dm-proxy's 57 exports have no `catch_unwind` firewall
date: 2026-12-27
track: ffi
priority: low
effort: M
rationale: dm-proxy's 57 exports have no `catch_unwind` firewall
evidence: `tools/dm-proxy`
action: Wrap each `fwd!` body and the two handwritten exports in `std::panic::catch_unwind(AssertUnwindSafe(...))`, returning `-1` (`SQL_ERROR`) on panic. One file.
source: docs/ffi/agreed-findings.md
plan: PT-26
updated: 2026-12-28
---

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
- **Status.** open.
- Resolved (2026-12-28, task refactor-a1-a2-dm-proxy-firewall, PR #1024): wrapped the dm-proxy exports in a `catch_unwind` firewall.
