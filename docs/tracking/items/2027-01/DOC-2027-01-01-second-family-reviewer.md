---
id: DOC-2027-01-01-second-family-reviewer
kind: issue
state: open
status_text: open (2027-01-01, archived draft)
title: second-family cold-read reviewer proposal (new agent, task-architect wiring, risky-diff hook)
date: 2027-01-01
track: workflow
priority: medium
effort: M
rationale: the cold-read proposer and the ADR-anchored adjudicator share one model family's priors; a second-family reviewer on risky diffs was proposed but not applied.
evidence: `docs/archive/agent-changes/second-family-reviewer.md`
action: apply the archived draft: add `.claude/agents/second-family-reviewer.md`, wire it into `.claude/agents/task-architect.md` on risky diffs, and extend `.claude/hooks/block-reviewer-writes.mjs`; restart lane shells and interactive sessions.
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
