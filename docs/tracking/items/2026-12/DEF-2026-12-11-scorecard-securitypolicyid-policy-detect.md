---
id: DEF-2026-12-11-scorecard-securitypolicyid-policy-detect
kind: def
state: resolved
status_text: resolved (2026-12-22, codeql-scorecard-hygiene)
title: Scorecard SecurityPolicyID: policy detected but not linked
date: 2026-12-11
track: ci
order: 156
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: ci
- Task: codeql-scorecard-hygiene
- Found by: architect, while triaging the code-scanning alerts after PR #432
- Observed: code scanning alert #71 (`Scorecard/SecurityPolicyID`,
  `refs/heads/main`) reports `score is 4: security policy file detected:
  Warn: no linked content found`, although `SECURITY.md` exists at the
  repository root and `README.md` links it.
- Expected: the repository security policy should be detected and linked;
  private vulnerability reporting is already enabled.
- Needed: verify the "Security > Policy" repository setting and re-run
  Scorecard. If the warning persists, investigate the Scorecard
  `SecurityPolicy` check; the fix is a settings/URL change, not a source edit.
- Resolved: task `codeql-scorecard-hygiene`: `SECURITY.md` contains linked URLs
  since #447 and the README links it, so the Scorecard Security-Policy check
  passes on the next run.
