---
name: codeql-triage
description: Pull open GitHub code scanning alerts, triage them into shipped-code defects, test-only findings, and false positives, and fix or dismiss them with human approval. Use when asked to work the code scanning list, CodeQL alerts, or security findings.
---

# Triage code scanning alerts

Use this skill when asked to "fix the code scanning alerts", "work the CodeQL
list", or "clean up security findings". Triage comes before code changes: most
alerts in this repository are intentional test fixtures, and changing tests to
silence the scanner would weaken them.

## Pull the list

```powershell
.\scripts\codeql-alerts.ps1
.\scripts\codeql-alerts.ps1 -Format Json -OutFile target\codeql-alerts.json
.\scripts\codeql-alerts.ps1 -ToolName Scorecard
```

The default is open CodeQL alerts. The equivalent UI filter is
https://github.com/flex-connect/flex-odbc/security/code-scanning?query=is%3Aopen+tool%3ACodeQL

For one alert's full detail:

```powershell
gh api repos/flex-connect/flex-odbc/code-scanning/alerts/<number>
```

## Triage each alert

Read the file at `path:line` and enough context to classify it:

- **Shipped defect** — the flagged value reaches a real sink in non-test code.
  Fix it with the smallest change and a regression test.
- **Test-only** — `#[cfg(test)]`, test helpers, ABI fixtures, or an assertion
  that a secret is absent. Propose dismissal with the reason "Used in tests";
  do not rewrite the test just to silence the scanner.
- **False positive** — the data flow is safe (redacted, not a secret, or the
  value cannot leave the process). Propose dismissal with the justification.

The `rust/hard-coded-cryptographic-value` alerts in `sdk/abi-tests` are
deterministic test credentials. The `rust/cleartext-logging` alerts include
negative assertions that a recorded request does not contain a secret; those
are test-only and must not be weakened.

## Rules for fixing

- One rule class per branch and PR (`fix/codeql-<slug>`), not one PR for every
  alert.
- Work in a worktree under `.worktrees/<slug>`; run `.\scripts\gate.ps1` before
  handoff, and remove the worktree with `git worktree remove` (and delete its
  branch) after the PR merges.
- Never dismiss an alert through the API without explicit approval. Dismissal
  is a security decision; report the proposed reason first.
- Do not change expected ODBC behavior, baselines, or test expectations to
  make an alert disappear.
- Scorecard alerts are repository settings and supply-chain practices, not
  code defects. Do not feed them into the code-fix loop.

## Report

Return a table sorted by severity with: alert number, rule, path:line,
classification, proposed action (fix, or dismiss with reason), and confidence.
Link each alert with its `html_url`.
