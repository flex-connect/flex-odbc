---
id: DEF-2026-12-06-spec-precedence-rule-in-claude-agent-fil
kind: def
state: resolved
status_text: resolved (2026-12-09 closeout)
title: Spec-precedence rule in `.claude/` agent files not updated
date: 2026-12-06
track: docs
order: 273
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: docs
- Found by: architect, while queue task `7-spec-precedence`
- Observed: the queue brief forbids writes under `.claude/` (the harness guards
  it), so the spec-precedence change landed in `CLAUDE.md`,
  `docs/deferred.md`, `docs/test-specs/README.md`, `DEVELOPMENT.md`, and ADR
  0006, but four `.claude/` statements still say a reference/capture conflict
  stops the task. Apply these in an interactive session, outside the queue:
  - `.claude/agents/task-tester.md:29` — replace "If the reference and a
    capture conflict, stop and report it. Do not choose." with: "The ODBC
    reference decides behavior and SQLSTATEs; a capture is the oracle only
    where the reference is silent or explicitly driver-defined. If a capture
    contradicts the reference, record the deviation in `docs/deferred.md` and
    proceed (an explicit `PENDING_REPLAY` entry, never the host expectation);
    escalate only when the reference is genuinely ambiguous."
  - `.claude/agents/task-architect.md:29` — replace "If the tester reports a
    reference/capture conflict, set `status: blocked` and stop; do not choose."
    with: "If the tester records a reference/capture deviation, keep it in
    `docs/deferred.md`; block only when the reference is genuinely ambiguous."
  - `.claude/agents/task-reviewer.md:16-18` — keep the independent fetch and
    add: "The reference decides behavior and SQLSTATEs; a contradicting
    capture is a documented deviation, not the expectation."
  - `.claude/skills/odbc-test-author/SKILL.md:21-28` — replace "captures are
    the concrete test oracle ... escalate to the user" with the same rule: the
    reference decides; a capture is the oracle only where the reference is
    silent or driver-defined; a contradiction is a documented deviation and
    may be an explicit `PENDING_REPLAY` entry; record and proceed, escalating
    only on genuine ambiguity.
  - `.claude/agents/task-coder.md:27` ("If a captured expectation looks wrong,
    stop and escalate.") should point at the same rule if it covers reference
    conflicts.
  - `.claude/rules/odbc-behavior.md` has no matching statement; no change.
- Expected: the decision of 2026-12-06 — the ODBC reference is authoritative;
  SQL Server captures are the oracle only where the reference is silent or
  driver-defined.
- Needed: apply the edits above before `7-spec-precedence-audit` and the
  `7-spec-fix-*` tasks rely on the new rule.
