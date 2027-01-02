# Model preset rollout

Archived from `docs/developer/ai-assisted-development.md` §3.1.

- 2026-12-19: the six-ledger benchmark passed under the `fable` alias
  (`11-second-family-reviewer`); the result is recorded in
  `docs/tracking/items/2026-12/WFL095-openrouter-model-presets-for-the-review.md`
  and the deferred entry is resolved. The benchmark detail is in
  [six-ledger-benchmark.md](./six-ledger-benchmark.md).
- 2026-12-21: the task roles were re-tiered for time: `task-coder`,
  `task-triage`, and `task-tester` moved to `haiku` (no reasoning), and
  `task-architect` and `task-reviewer` moved to `sonnet` (medium reasoning).
  Reasoning was the dominant cost: after PR #755 the median coder stage rose
  from 8.5 to 22.5 minutes and thinking was about 60% of output tokens.
  `task-reviewer` keeps medium reasoning rather than max as the quality gate;
  the six-review ledger rule still applies if review quality regresses.
- 2026-12-25: `task-triage` moved back to `sonnet` (medium reasoning): the
  runner starts `task-triage` directly on sonnet, and the first-pass diagnosis
  should reason at the same tier as the architect that receives a `repair`
  verdict.
- 2027-01-01: the operator applied the archived draft
  `docs/archive/agent-changes/second-family-reviewer.md` with the trigger
  narrowed to FFI changes only: `.claude/agents/second-family-reviewer.md`
  exists, `task-architect` spawns it on `sdk/src/odbc/ffi/` diffs, and
  `block-reviewer-writes.mjs` denies its writes.
