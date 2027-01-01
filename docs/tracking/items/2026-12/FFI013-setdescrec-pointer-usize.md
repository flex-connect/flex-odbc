---
id: FFI013-setdescrec-pointer-usize
kind: grooming
state: wontfix
status_text: resolved (2026-12-30, informational)
title: `SQLSetDescRec` stores app pointers as `usize` (informational)
date: 2026-12-27
track: ffi
priority: low
effort: M
rationale: `SQLSetDescRec` stores app pointers as `usize` (informational)
evidence: `SQLSetDescRec` stores app pointers as `usize` (`statement/descriptor.rs:888-891`); no deref.
action: informational: no deref; record only
source: docs/ffi/agreed-findings.md
plan: PT-26
updated: 2026-12-30
---

- Evidence: `SQLSetDescRec` stores app pointers as `usize` (`statement/descriptor.rs:888-891`); no deref.
- Status: still open (informational)
- Resolved (2026-12-30, informational): `SQLSetDescRec` stores app pointers as
  `usize` (`sdk/src/odbc/ffi/statement/descriptor.rs:888-891`), but the stored
  values are never dereferenced; they are round-tripped as opaque values. No
  defect. Closed as wontfix; reopen only if a deref is introduced.
