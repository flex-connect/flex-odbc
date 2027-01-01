---
id: DOC-2027-01-01-second-family-reviewer
kind: issue
state: resolved
status_text: resolved (2027-01-01, second-family reviewer applied for FFI diffs, PR #1224)
title: second-family cold-read reviewer proposal (new agent, task-architect wiring, risky-diff hook)
date: 2027-01-01
track: workflow
priority: medium
effort: M
rationale: the cold-read proposer and the ADR-anchored adjudicator share one model family's priors; a second-family reviewer on FFI diffs was proposed and applied on 2027-01-01.
evidence: `docs/archive/agent-changes/second-family-reviewer.md`
action: applied: added `.claude/agents/second-family-reviewer.md`, wired it into `.claude/agents/task-architect.md` on FFI diffs, extended `.claude/hooks/block-reviewer-writes.mjs`, and narrowed `scripts/check-risky-diff.ps1` to `sdk/src/odbc/ffi/`; restart lane shells and interactive sessions.
source: docs/archive/agent-changes/second-family-reviewer.md
updated: 2027-01-01
---

- Function: workflow
- Found by: docs cleanup step 5 (archived `docs/agent-changes/` pending drafts)
- Observed: `docs/archive/agent-changes/second-family-reviewer.md` is an
  unapplied proposal for a second-family cold-read reviewer spawned on risky
  diffs after `task-reviewer`, with a new agent file, `task-architect.md`
  wiring, and a `block-reviewer-writes.mjs` hook edit.
- Expected: the proposal is applied or explicitly declined; the archived draft
  carries the full text and apply steps.
- Needed: apply the archived draft (new `.claude/agents/second-family-reviewer.md`,
  the four `task-architect.md` edits, the conditional hook edit, and a lane
  restart), or record why it is declined.
- Resolved (2027-01-01): applied the archived draft with the trigger narrowed
  to FFI changes only (`sdk/src/odbc/ffi/`): added the `fable`-alias agent,
  wired `task-architect` and the queue-runner brief, extended the read-only
  hook, and updated the guide and `scripts/check-risky-diff.ps1` self-tests.
- PR: #1224
