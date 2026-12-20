# Implementation brief: security audit tool

- Status: applied 2026-12-20 (`f9334e91`); the `security-audit` skill, the
  `security-cartographer`/`security-evaluator` agents, and `scripts/audit.ps1`
  are present.

## Goal

Add an on-demand **security audit** modeled on the existing architecture audit.
It must answer two questions with evidence:

1. Did we accidentally dismiss a real security issue? Re-review every
   dismissed CodeQL alert against the standing policy, the dismissal comment,
   and the code at the flagged location.
2. Does the code match the human review document? Compare
   `docs/security-review.md` with the implementation, its comments, and its
   tests, in both directions.

The audit is read-only for code and policy. It produces a cumulative findings
ledger for the operator; it never fixes, dismisses, un-dismisses, commits, or
pushes.

## Read first

- `.claude/skills/architecture-audit/SKILL.md` — the pattern to mirror.
- `.claude/agents/architecture-cartographer.md` and
  `.claude/agents/architecture-evaluator.md` — the agent pattern.
- `scripts/audit.ps1` and `scripts/check-audit-deliverable.ps1` — the wrapper
  and cumulative-ledger guard.
- `docs/security-review.md` — the human policy, including the
  approved-false-positive table (the 2026-12-13 perf-tool row lands with
  PR #568; if it is not in the tree yet, say so and treat the table as the
  current policy source).
- `scripts/codeql-alerts.ps1` — read-only alert listing.
- `scripts/queue-runner.ps1`: `Get-CodeQlAlertLocationClass`,
  `Get-CodeQlDismissalDecision`, `Invoke-CodeQlAlertDismissal`, and the
  `delivery-codeql-dismissal` self-tests.

## Files to create

- `.claude/skills/security-audit/SKILL.md`
- `.claude/agents/security-cartographer.md`
- `.claude/agents/security-evaluator.md`
- `docs/security/agreed-findings.md` — tracked, cumulative, `S` finding IDs.
- `docs/security/security-map.md` — git-ignored snapshot written by the
  cartographer.
- `docs/security/security-review.md` — git-ignored snapshot written by the
  evaluator.
- `.claude/commands/security-audit.md` — optional convenience command that
  invokes the skill.

## Files to modify

- `scripts/audit.ps1`: add `security` to `-Kind`; deliverable
  `docs/security/agreed-findings.md`; prefix `S`; skill `security-audit`.
- `scripts/check-audit-deliverable.ps1`: accept prefix `S` (and `W` if the
  workflow audit brief lands in the same change) and extend `-SelfTest`.
- `.gitignore`: ignore `docs/security/security-map.md` and
  `docs/security/security-review.md`.
- `docs/ai-assisted-development.md`: add the audit roles to the role table and
  the source-of-truth map, and link the security ledger.
- `README.md`: add the security audit to the documentation list.

## Agent definitions

`security-cartographer` (model: sonnet; tools: Read, Glob, Grep, PowerShell,
Write; writes only `docs/security/security-map.md`):

- Extract the approved rule/path classes and dates from
  `docs/security-review.md`.
- Map the implementation of those classes in `scripts/queue-runner.ps1`:
  `Get-CodeQlAlertLocationClass`, `Get-CodeQlDismissalDecision`,
  `Invoke-CodeQlAlertDismissal`, the dismissal reason/comment, and the
  `delivery-codeql-dismissal` self-tests.
- List every dismissed CodeQL alert with
  `.\scripts\codeql-alerts.ps1 -State dismissed -Format Json` (or the
  equivalent `gh api`), including number, rule, severity, path, line, message,
  dismissal reason/comment, dismissed-by, and dismissed-at where available.
- Read the code at each dismissed location and record the surrounding
  source (the sink, the data it logs, and whether it is a real secret).
- Inventory the security surfaces named in `docs/security-review.md`:
  FFI boundary, authentication, TLS, token handling, diagnostics, registry and
  configuration parsing, samples that carry credentials, dependencies.
- For each surface, list the code files, the tests, and the doc section.
- Report gaps and open questions. Do not judge design and do not edit code.

`security-evaluator` (model: opus; tools: Read, Glob, Grep, PowerShell,
WebFetch; writes only `docs/security/security-review.md`):

- For every dismissed alert: verify it matches an approved rule/path class and
  approval date; verify the code at the location does not log, print, or emit a
  real secret, credential, token, password, connection string, or unredacted
  error; verify the dismissal reason/comment is accurate; verify the dismissal
  is attributable to the PR under the policy.
- Compare the policy table in `docs/security-review.md` with the code and the
  self-tests in both directions: every documented rule/path has an
  implementation and a test; every code allowance is documented; no stale row.
- Apply the five-point security checklist from `docs/security-review.md` to
  the inventory: no secrets in logs/SQLSTATE/error strings; token zeroization;
  TLS verification never disabled; lengths validated before allocation/read;
  registry and configuration values treated as untrusted.
- Re-verify every prior finding in `docs/security/agreed-findings.md` and
  report its status in a "Prior findings" section; never drop or renumber IDs.
- Cite exact `file:line`. A high or medium finding is never withdrawn or
  rejected; if unresolved, record it as **Disputed — human decision required**
  with both sides and the exact question.

## Skill stages

Mirror `architecture-audit`:

1. **Cartographer** — spawn `security-cartographer` with the base commit, the
   policy doc, the dismissed-alert dump, and the security surfaces. It writes
   only the map.
2. **Evaluator** — spawn `security-evaluator` with the map and the prior
   ledger. It writes only the review.
3. **Reconciliation** — the architect/human session writes
   `docs/security/agreed-findings.md`:
   - header: date, base commit, inputs, counts;
   - Accepted table and one section per finding (`S` ID, severity, evidence,
     problem, smallest fix, scope);
   - Disputed — human decision required;
   - Withdrawn (low, with new evidence), Rejected (non-actionable), Accepted
     by design;
   - Suggested order.
   - At most two counter-rounds; high/medium disputes always go to the human.
   - No code changes; each accepted finding maps to one reviewable PR.

The ledger is cumulative: read the committed ledger first, re-verify every
prior `S` ID, carry forward unresolved findings with refreshed evidence, add
new IDs, and never renumber/reuse/delete. Run
`.\scripts\check-audit-deliverable.ps1 -Prefix S -Deliverable docs/security/agreed-findings.md`
after writing. The agent must not commit or push; when run through
`scripts/audit.ps1 -Kind security`, the wrapper snapshots, guards, and commits
the ledger after a pass.

## Guardrails

- Agents never edit code, tests, specs, baselines, configuration, or policy.
- No agent may dismiss or un-dismiss an alert; findings only.
- High/medium findings cannot be withdrawn or rejected by an agent.
- `.claude/` writes are guarded in queue tasks: create the skill and agent
  files interactively, not from a queue lane.
- The audit never changes source. It produces the ledger and a report.

## Verification

- `.\scripts\check-audit-deliverable.ps1 -Prefix S -SelfTest` passes.
- `.\scripts\audit.ps1 -Kind security -WhatIf` prints the brief and changes
  nothing.
- `.\scripts\queue-runner.ps1 -SelfTestTooling` passes if the runner tests or
  dismissal code changed.
- `.\scripts\gate.ps1 -Base origin/main` passes.
- Run the skill against a clean tree; confirm the ledger preserves every prior
  `S` ID and that the evaluator names dismissed alert #103 and every other
  dismissed alert with its location and verdict.

## Acceptance

- The skill, both agents, the ledger paths, and the wrapper kind exist.
- A fresh run produces `docs/security/agreed-findings.md` with `S` IDs and a
  complete dismissed-alert review.
- The policy table and `Get-CodeQlDismissalDecision` agree; every approved
  class has a self-test; every code allowance is documented.
- No source, test, spec, baseline, config, or policy change is made by the
  audit.
