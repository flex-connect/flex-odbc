---
id: FFI010-catch-unwind-recovery
kind: grooming
state: wontfix
status_text: resolved (2026-12-30, informational)
title: recovery after `catch_unwind` (informational)
date: 2026-12-27
track: ffi
priority: low
effort: M
rationale: recovery after `catch_unwind` (informational)
evidence: Recovery after `catch_unwind` at `common.rs:60-77` and `setup/src/ffi.rs:64-76`; `post_installer_error` (`installer.rs:120-131`) has no panic path beyond allocation abort.
action: harden: document recovery after `catch_unwind`; no concrete defect
source: docs/ffi/agreed-findings.md
plan: PT-26
updated: 2026-12-30
---

- Evidence: Recovery after `catch_unwind` at `common.rs:60-77` and `setup/src/ffi.rs:64-76`; `post_installer_error` (`installer.rs:120-131`) has no panic path beyond allocation abort.
- Status: still open (informational)
- Resolved (2026-12-30, informational): this records the recovery behavior, not
  a defect. Recovery after `catch_unwind` is at `sdk/src/odbc/ffi/common.rs:60-77`
  and `setup/src/ffi.rs:64-76`; `post_installer_error`
  (`setup/src/installer.rs:120-131`) has no panic path beyond allocation abort.
  No concrete broken state was found. Closed as wontfix; reopen only if a
  concrete recovery defect is found.
