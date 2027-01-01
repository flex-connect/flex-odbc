---
id: TST009-harness-doc-one-test-claim
kind: issue
state: resolved
status_text: resolved (2026-12-28, task Q9, PR #1045)
title: Harness doc comment falsely says each test binary runs one test
date: 2026-12-27
track: testing
priority: low
effort: M
rationale: Harness doc comment falsely says each test binary runs one test
evidence: `test-harness/src/lib.rs`
action: Correct the comment to state the `--test-threads=1` requirement.
source: docs/testing/agreed-findings.md
plan: PT-30
updated: 2026-12-31
---

- **Evidence.** `test-harness/src/lib.rs:8-10` ("Each test binary runs a single
  test, so the process-global environment variables ... cannot race with
  another test in the same process"); `DEVELOPMENT.md:1174-1176`
  (`--test-threads=1` requirement).
- **Claim vs proof.** The comment claims each test binary runs a single test;
  test binaries contain many tests and isolation depends on `--test-threads=1`.
- **Problem.** The comment can mislead a future test author into adding a
  parallel test.
- **Smallest proposed fix.** Correct the comment to state the
  `--test-threads=1` requirement.
- **Scope.** One reviewable PR (`test-harness/src/lib.rs`).
- **Status.** open.
- PR: #1045
- Resolved (2026-12-28, task Q9): the harness doc comment in
  `test-harness/src/lib.rs` now states that test binaries contain many tests
  and that isolation depends on `--test-threads=1`.
