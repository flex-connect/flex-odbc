---
id: WFL042-reviewed-without-implemented-checkpoint
kind: issue
state: resolved
status_text: resolved (2026-12-30, branch fix/implemented-checkpoint-guard)
title: reviewed checkpoint accepted without the implemented checkpoint
date: 2026-12-30
track: workflow
priority: medium
effort: S
rationale: the architect brief says the runner opens the PR at stage implemented, but queue-control accepts a reviewed checkpoint from fixture_committed, so the early PR submit is skipped and the branch stays local during review.
evidence: `scripts/queue-control.ps1`, `scripts/queue-runner/briefs.ps1`, `docs/ai-assisted-development.md`, `docs/queue-lanes.md`
action: refuse a reviewed checkpoint until the task has reached implemented (or reviewed/pr_open), state the requirement in the architect brief, and add a queue-control self-test.
source: operator note (2026-12-30)
updated: 2026-12-30
---

- Function: workflow
- Found by: operator note (2026-12-30)
- Observed: W22's architect checkpointed `reviewed` directly from
  `fixture_committed`, skipping `implemented`. The runner only opens the PR
  early at `implemented`, so the branch was never pushed during review and
  delivery had to push it at `reviewed`.
- Expected: a `reviewed` checkpoint is refused until the task has reached
  `implemented`, so the early PR submit cannot be skipped.
- Needed: guard the `-Checkpoint -Stage reviewed` transition, state the
  requirement in the architect brief, document it, and add a self-test.
- Resolved (2026-12-30, branch `fix/implemented-checkpoint-guard`):
  `queue-control.ps1 -Checkpoint -Stage reviewed` throws when the task stage is
  not `implemented`, `reviewed`, or `pr_open`; `Build-ArchitectBrief` says to
  checkpoint `implemented` before `reviewer-start`; `docs/ai-assisted-development.md`
  and `docs/queue-lanes.md` record the guard; the queue-control self-test
  covers the refusal, the accepted transition, and a repeated `reviewed`
  checkpoint.
