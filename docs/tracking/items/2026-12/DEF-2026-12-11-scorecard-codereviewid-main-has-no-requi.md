---
id: DEF-2026-12-11-scorecard-codereviewid-main-has-no-requi
kind: def
state: resolved
status_text: resolved (accepted risk)
title: Scorecard CodeReviewID: `main` has no required approving review
date: 2026-12-11
track: ci
order: 155
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: ci
- Found by: architect, while triaging the code-scanning alerts after PR #432
- Observed: code scanning alert #72 (`Scorecard/CodeReviewID`, `refs/heads/main`)
  reports `score is 0: Found 0/22 approved changesets`. The pin and
  token-permission findings were fixed in PR #432; this one is a repository
  setting, not code.
- Expected: branch protection on `main` should require an approving review
  before merge, so recent changesets record an approval.
- Resolution: accepted risk; required approvals stay off. They would gate every
  agent-driven PR on a human approver and slow the queue. Behavior is instead
  covered by the written specs, the SQL Server captures, the reviewer role, and
  the required status checks. Revisit if the maintainer count grows.
