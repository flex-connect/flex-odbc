---
id: FFI008-remaining-panic-sites
kind: grooming
state: wontfix
status_text: resolved (2026-12-30, informational)
title: remaining ~30 panic sites unchanged (informational count)
date: 2026-12-27
track: ffi
priority: low
effort: M
rationale: remaining ~30 panic sites unchanged (informational count)
evidence: Dialog path fixed (FFI019/FFI020/FFI025); remaining ~30 panic sites unchanged (`connect.rs`, `result_set.rs`, `launcher.rs`, `setup_engine/engine.rs`, `provider.rs`).
action: record the remaining panic-site count; no task (informational)
source: docs/ffi/agreed-findings.md
plan: PT-26
updated: 2026-12-30
---

- Evidence: Dialog path fixed (FFI019/FFI020/FFI025); remaining ~30 panic sites unchanged (`connect.rs`, `result_set.rs`, `launcher.rs`, `setup_engine/engine.rs`, `provider.rs`).
- Status: still open (informational count)
- Resolved (2026-12-30, informational): this is a recorded count, not a defect.
  The dialog-path panic sites were fixed in FFI019/FFI020/FFI025; the remaining
  ~30 sites in `connect.rs`, `result_set.rs`, `launcher.rs`,
  `setup_engine/engine.rs`, and `provider.rs` are unchanged and no task is
  planned. Closed as wontfix; reopen only if a concrete panic path is found.
