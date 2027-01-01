---
id: DP020-large-files-agent-tooling
kind: grooming
state: resolved
status_text: resolved (2026-12-28, task DP020-large-files-agent-tooling, PR #1058)
title: very large source files fight the agent's read and edit tools
date: 2026-12-27
track: design-patterns
priority: high
effort: L
rationale: very large source files fight the agent's read and edit tools
evidence: Defect: `sdk/src/odbc/ffi/statement.rs` 9,917 lines; `sdk/abi-tests/tests/statement.rs` 560 KB; `catalog.rs` 465 KB; `test-harness/src/bin/mock_sidecar.rs` 412 KB; `sdk/src/odbc/convert/parameter.rs` 253 KB; `test-harness/src/lib.rs` 239 KB; `function_baseline_replay.rs` 226 KB; `sdk/src/odbc/descriptor.rs` 211 KB; `scripts/queue-runner.ps1` 483 KB.
action: accepted (partial, medium) → `11-abi-tests-split`, `11-mock-sidecar-split`, `11-convert-descriptor-split`, `11-rs-line-budget`; `ffi/statement.rs` by design; `queue-runner.ps1` operator-applied.
source: docs/workflow/agreed-findings.md
plan: PT-23
updated: 2026-12-31
---

- Defect: `sdk/src/odbc/ffi/statement.rs` 9,917 lines;
  `sdk/abi-tests/tests/statement.rs` 560 KB; `catalog.rs` 465 KB;
  `test-harness/src/bin/mock_sidecar.rs` 412 KB;
  `sdk/src/odbc/convert/parameter.rs` 253 KB; `test-harness/src/lib.rs`
  239 KB; `function_baseline_replay.rs` 226 KB;
  `sdk/src/odbc/descriptor.rs` 211 KB; `scripts/queue-runner.ps1` 483 KB.
- Correction: splitting `ffi/statement.rs` is rejected by F12 (ADR 0003 §4,
  D16 allow a per-domain FFI module); the logic-extraction parts are tasked
  separately (ARC068, ARC069, ARC078, ARC079). `queue-runner.ps1` is executed by
  the lane runner while a task edits it, so its split is operator-applied with
  both lanes stopped.
- Disposition: accepted (partial, medium) → `11-abi-tests-split`,
  `11-mock-sidecar-split`, `11-convert-descriptor-split`,
  `11-rs-line-budget`; `ffi/statement.rs` by design; `queue-runner.ps1`
  operator-applied.
- Grok 2026-12-24: M11 (matched; splits landed, `mock_sidecar/mod.rs` 10,372
  lines and other large files remain).
- Task: DP020-large-files-agent-tooling
- PR: #1058
- Resolved (2026-12-28, task DP020-large-files-agent-tooling): narrowed scope completed — catalog ABI
  tests split by function, descriptor and parameter tests split by
  responsibility, test-harness and function-baseline replay split into module
  directories, and repeated ABI fixture setup deduplicated; remaining large
  files stay deferred.
