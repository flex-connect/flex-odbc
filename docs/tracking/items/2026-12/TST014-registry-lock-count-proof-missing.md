---
id: TST014-registry-lock-count-proof-missing
kind: issue
state: resolved
status_text: resolved (2026-12-28, task Q14, PR #1048)
title: Comment claims a registry lock-count proof that does not exist
date: 2026-12-27
track: testing
priority: low
effort: M
rationale: Comment claims a registry lock-count proof that does not exist
evidence: `test-harness/tests/fetch_call_cost.rs`
action: Add a unit test that counts registry locks during a fetch, or correct the comment.
source: docs/testing/agreed-findings.md
plan: PT-30
updated: 2026-12-31
---

- **Evidence.** `test-harness/tests/fetch_call_cost.rs:5-6` ("The registry lock
  count and the reused scratch buffers ... are proven by `sdk/` unit tests");
  scratch proof `sdk/src/odbc/ffi/statement/mod.rs:1415`; allocation proof
  `sdk/src/odbc/convert/text.rs:574,613`; no registry lock-count test found in
  `sdk/src`.
- **Claim vs proof.** The comment claims the registry lock count is proven by
  SDK unit tests; no such test exists.
- **Problem.** The lock-count claim is unverified; a regression in registry
  locking during fetch would not be caught.
- **Smallest proposed fix.** Add a unit test that counts registry locks during
  a fetch, or correct the comment.
- **Scope.** One reviewable PR (`test-harness/tests/fetch_call_cost.rs` or
  `sdk/src`).
- **Status.** open.
- PR: #1048
- Resolved (2026-12-28, task Q14): the comment in
  `test-harness/tests/fetch_call_cost.rs` now states that the reused scratch
  buffers and the O(1) per-cell text allocations are proven by `sdk/` unit
  tests, and that the registry lock is released before any round trip by
  construction; no unit test counts registry locks.
