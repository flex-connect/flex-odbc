---
id: FFI007-param-array-offset-overflow
kind: issue
state: resolved
status_text: resolved (2026-12-29, task refactor-a7-param-array-wrapping, PR #1038)
title: parameter array offsets use plain `+` (debug panic vs release wrap)
date: 2026-12-27
track: ffi
priority: low
effort: L
rationale: parameter array offsets use plain `+` (debug panic vs release wrap)
evidence: `sdk/src/odbc/convert/parameter/array.rs`
action: Use `wrapping_add`/`wrapping_mul` for the same behavior in both builds.
source: docs/ffi/agreed-findings.md
plan: PT-18, PT-26
updated: 2026-12-29
---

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
- **Status.** open. From the Grok review reconciliation (Grok 2026-12-24
  Minor 9); re-verified at HEAD `c5795686`.
- Resolved (2026-12-29, task refactor-a7-param-array-wrapping, PR #1038):
  `binding_for_set` uses `wrapping_mul`/`wrapping_add` for the value and
  indicator offsets; unit test covers the wrap behavior.
