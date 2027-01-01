---
id: FFI012-param-nul-scan-buffer-length
kind: grooming
state: resolved
status_text: resolved (2026-12-29, task refactor-g5-12-nts-scan-cap, PR #1040)
title: parameter NUL scan runs to `MAX_PARAMETER_BYTES` regardless of `buffer_length`
date: 2026-12-27
track: ffi
priority: low
effort: L
rationale: parameter NUL scan runs to `MAX_PARAMETER_BYTES` regardless of `buffer_length`
evidence: `convert/parameter/character.rs:25,46` and `binary.rs:34,54` NUL scan to `MAX_PARAMETER_BYTES` regardless of `buffer_length`; no task.
action: bound the NUL scan by `buffer_length`
source: docs/ffi/agreed-findings.md
plan: PT-18
updated: 2026-12-29
---

- Evidence: `convert/parameter/character.rs:25,46` and `binary.rs:34,54` NUL scan to `MAX_PARAMETER_BYTES` regardless of `buffer_length`; no task.
- Status: still open
- Resolved (2026-12-29, task refactor-g5-12-nts-scan-cap, PR #1040): the
  SQL_NTS scan stops at `buffer_length` when `buffer_length > 0` and keeps the
  `MAX_PARAMETER_BYTES` cap when `buffer_length <= 0`; unit tests cover both
  `character_bytes` and `binary_bytes`.
