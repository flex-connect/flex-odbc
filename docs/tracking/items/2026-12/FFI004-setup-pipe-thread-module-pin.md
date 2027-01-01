---
id: FFI004-setup-pipe-thread-module-pin
kind: issue
state: resolved
status_text: resolved (2026-12-29, task A4, PR #1091)
title: setup provider pipe threads detach without a module pin when the job object is unavailable
date: 2026-12-27
track: ffi
priority: medium
effort: M
rationale: setup provider pipe threads detach without a module pin when the job object is unavailable
evidence: `sdk/src/setup_engine/provider.rs`
action: Call `pin_module` before the provider spawns its pipe threads (add a `PinSite::Provider`), or wait a short bound for the threads after killing the child and pin only if they are still running.
source: docs/ffi/agreed-findings.md
plan: PT-13
updated: 2026-12-31
---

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
- **Status.** open. From the Grok review reconciliation (Grok 2026-12-24 M2);
  re-verified at HEAD `c5795686`.
- PR: #1091
- Resolved (2026-12-29, task A4): `PinSite::Provider` added and `pin_module` called before the setup provider spawns its writer/reader pipe threads, so a detached thread keeps the DLL mapped when the per-invocation job is unavailable; pin failure terminates the job, reaps the child, and returns `ProviderError::ModulePin`.
