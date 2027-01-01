---
description: Run the security audit. Usage: /security-audit [base commit]
---

Run the `security-audit` skill exactly as written in
`.claude/skills/security-audit/SKILL.md`. It is read-only for source and
policy: it re-reviews every dismissed CodeQL alert against the policy, the
dismissal comment, and the code, and it checks `docs/developer/security-review.md`
against the implementation and tests in both directions.

Argument: `$ARGUMENTS` (the base commit; default `origin/main`).

Do not edit code, tests, specs, baselines, configuration, or policy, and do not
dismiss or un-dismiss an alert. Write the cumulative ledger
`docs/audits/security/agreed-findings.md` with `SEC` finding IDs and keep every prior ID.
Snapshots `docs/security/security-map.md` and `docs/security/security-review.md`
are git-ignored and written only by the two agents.

For an unattended run, the user runs `.\scripts\audit.ps1 -Kind security` in a
separate terminal; that wrapper snapshots, guards, and commits the ledger after
a pass and never pushes. Report the ledger path, the dismissed alerts reviewed,
and any disputed finding that needs a human decision.
